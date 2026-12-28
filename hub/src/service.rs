use std::collections::{BTreeMap, HashMap};
use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{anyhow, bail, Context, Result};
use chrono::{SecondsFormat, Utc};
use parking_lot::Mutex;
use semver::Version;
use serde::Deserialize;
use serde_json::Value;

use crate::catalog::{builtin_catalog, bundled_bytes};
use crate::events::{EventSink, RpcOutcome};
use crate::github::{
    find_checksum_asset, pick_hub_asset, pick_module_asset, release_version, validate_catalog_file, verify_checksum, GitHub,
    MAX_HUB_BYTES, MAX_PACKAGE_BYTES, MAX_TEXT_ASSET_BYTES,
};
use crate::models::{
    is_compatible, normalize_repo, validate_branch, validate_module_id, AppInfo, BootstrapState, CatalogCache,
    CatalogEntry, CatalogFile, CatalogView, Config, ConfigPatch, HubUpdateView, LifecycleAction, Manifest, ModuleView,
    ReleaseInfo, HUB_SCHEMA_VERSION, KIND_DRIVER, KIND_PROGRAM, KIND_TWEAK,
};
use crate::package::{append_hub_log, prepare_package, recover_stale_installations, scan_installed, write_temp_file};
use crate::paths::{unix_millis_now, AppPaths};
use crate::runtime::ModuleRunner;

pub const HUB_VERSION: &str = env!("CARGO_PKG_VERSION");
const GUIDE_TEXT: &str = include_str!("../../docs/MODULE_GUIDE.md");

#[derive(Debug, Clone, Default)]
struct HubUpdateRuntime {
    configured: bool,
    state: String,
    latest_version: Option<String>,
    available: bool,
    notes: Option<String>,
    published_at: Option<String>,
    asset_name: Option<String>,
    download_url: Option<String>,
    checksum_url: Option<String>,
    size: Option<u64>,
    ready_path: Option<PathBuf>,
    error: Option<String>,
    checked_at: Option<String>,
}

impl HubUpdateRuntime {
    fn disabled() -> Self {
        Self { configured: false, state: "disabled".into(), ..Self::default() }
    }

    fn idle() -> Self {
        Self { configured: true, state: "idle".into(), ..Self::default() }
    }
}

#[derive(Debug, Clone)]
struct CatalogStatus {
    source: String,
    fetched_at: Option<String>,
    error: Option<String>,
    remote_count: usize,
}

#[derive(Debug, Deserialize)]
struct IpcRequest {
    id: u64,
    cmd: String,
    #[serde(default)]
    args: Value,
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct WindowArgs {
    action: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RepoArgs {
    repo: String,
}

pub struct HubService {
    paths: Arc<AppPaths>,
    events: EventSink,
    config: Mutex<Config>,
    catalog_cache: Mutex<Vec<CatalogEntry>>,
    catalog_status: Mutex<CatalogStatus>,
    available_updates: Mutex<HashMap<String, String>>,
    hub_update: Mutex<HubUpdateRuntime>,
    runner: ModuleRunner,
    install_lock: Mutex<()>,
    check_lock: AtomicBool,
    exit_requested: AtomicBool,
    background_started: AtomicBool,
    started_at: Instant,
    startup_ms: AtomicU64,
}

impl HubService {
    pub fn new(paths: Arc<AppPaths>, events: EventSink, started_at: Instant) -> Result<Arc<Self>> {
        paths.ensure()?;
        let config = load_config(&paths);
        let (catalog_cache, catalog_status) = load_catalog_cache(&paths);
        let hub_update = initial_hub_update(&config);
        let runner = ModuleRunner::new(events.clone());
        let service = Arc::new(Self {
            paths: paths.clone(),
            events,
            config: Mutex::new(config.clone()),
            catalog_cache: Mutex::new(catalog_cache),
            catalog_status: Mutex::new(catalog_status),
            available_updates: Mutex::new(HashMap::new()),
            hub_update: Mutex::new(hub_update),
            runner,
            install_lock: Mutex::new(()),
            check_lock: AtomicBool::new(false),
            exit_requested: AtomicBool::new(false),
            background_started: AtomicBool::new(false),
            started_at,
            startup_ms: AtomicU64::new(0),
        });
        for note in recover_stale_installations(&paths) {
            append_hub_log(&paths, &note);
        }
        service.persist_config(&config)?;
        service.seed_demos()?;
        Ok(service)
    }

    pub fn paths(&self) -> &AppPaths {
        &self.paths
    }

    fn config_snapshot(&self) -> Config {
        self.config.lock().clone()
    }

    fn persist_config(&self, config: &Config) -> Result<()> {
        let bytes = serde_json::to_vec_pretty(config)?;
        crate::paths::atomic_write(&self.paths.config_file, &bytes)
    }

    fn seed_demos(&self) -> Result<()> {
        if self.config.lock().seeded_demos {
            return Ok(());
        }
        for (entry, bytes) in crate::catalog::bundled_entries() {
            if self.installed(&entry.id)?.is_some() {
                continue;
            }
            match self.install_bytes_internal(bytes, Some(&entry.id), None, None, true) {
                Ok(_) => {}
                Err(error) => append_hub_log(&self.paths, &format!("Не удалось установить встроенный модуль {}: {error:#}", entry.id)),
            }
        }
        let mut guard = self.config.lock();
        guard.seeded_demos = true;
        self.persist_config(&guard)?;
        Ok(())
    }

    pub fn start_background(self: &Arc<Self>) {
        if self.background_started.swap(true, Ordering::SeqCst) {
            return;
        }
        let weak = Arc::downgrade(self);
        let _ = thread::Builder::new().name("dopehub-maintenance".into()).spawn(move || {
            thread::sleep(Duration::from_millis(3200));
            let mut last_attempt: Option<Instant> = None;
            let mut last_catalog_attempt: Option<Instant> = None;
            loop {
                let Some(service) = weak.upgrade() else { break };
                let config = service.config_snapshot();
                let interval = Duration::from_secs(config.check_interval_hours.clamp(1, 168) * 3600);
                // The remote catalog lives in raw.githubusercontent.com and is not
                // subject to the REST API rate limit. Fetch it before the update
                // check so brand-new catalog entries show up on their own.
                if config.auto_check_updates && !config.catalog_repo.trim().is_empty() {
                    let catalog_due = last_catalog_attempt.map(|at| at.elapsed() >= interval).unwrap_or(true);
                    if catalog_due {
                        last_catalog_attempt = Some(Instant::now());
                        match service.refresh_catalog() {
                            Ok(message) => append_hub_log(&service.paths, &format!("Автообновление каталога: {message}")),
                            Err(error) => append_hub_log(
                                &service.paths,
                                &format!("Автообновление каталога не удалось: {error:#}"),
                            ),
                        }
                    }
                }
                let due = config.auto_check_updates && last_attempt.map(|at| at.elapsed() >= interval).unwrap_or(true);
                if due {
                    last_attempt = Some(Instant::now());
                    match service.check_updates(true) {
                        Ok(message) => append_hub_log(&service.paths, &format!("Автопроверка обновлений: {message}")),
                        Err(error) => {
                            let message = format!("{error:#}");
                            append_hub_log(&service.paths, &format!("Автопроверка обновлений не удалась: {message}"));
                            service.events.toast("warning", "Не удалось проверить обновления", message);
                        }
                    }
                }
                if service.exit_requested.swap(false, Ordering::SeqCst) {
                    service.events.request_exit();
                    break;
                }
                service.runner.reap_finished();
                drop(service);
                thread::sleep(Duration::from_secs(15));
            }
        });
    }

    // -----------------------------------------------------------------------
    // IPC entry point
    // -----------------------------------------------------------------------

    pub fn handle_ipc(self: &Arc<Self>, raw: String) {
        let service = self.clone();
        let _ = thread::Builder::new().name("dopehub-ipc".into()).spawn(move || {
            let request: IpcRequest = match serde_json::from_str(&raw) {
                Ok(request) => request,
                Err(error) => {
                    append_hub_log(&service.paths, &format!("Некорректный IPC-запрос: {error}"));
                    return;
                }
            };
            let outcome = match service.dispatch(&request.cmd, &request.args) {
                Ok(data) => RpcOutcome::ok(data),
                Err(error) => RpcOutcome::err(format!("{error:#}")),
            };
            service.events.respond(request.id, outcome);
            if service.exit_requested.swap(false, Ordering::SeqCst) {
                service.events.request_exit();
            }
        });
    }

    fn dispatch(&self, cmd: &str, args: &Value) -> Result<Value> {
        match cmd {
            "bootstrap" => Ok(serde_json::to_value(self.bootstrap()?)?),
            "refreshCatalog" => Ok(Value::String(self.refresh_catalog()?)),
            "saveConfig" => {
                let patch: ConfigPatch = serde_json::from_value(args.get("patch").cloned().unwrap_or(Value::Null))
                    .context("Некорректные параметры настроек")?;
                Ok(Value::String(self.save_config(patch)?))
            }
            "installModule" => {
                let id = arg_str(args, "id")?;
                Ok(Value::String(self.install_module(&id)?))
            }
            "installFromRepo" => {
                let parsed: RepoArgs = serde_json::from_value(args.clone()).context("Не указан репозиторий")?;
                Ok(Value::String(self.install_from_repo_command(&parsed.repo)?))
            }
            "uninstallModule" => {
                let id = arg_str(args, "id")?;
                Ok(Value::String(self.uninstall_module(&id)?))
            }
            "setModuleEnabled" => {
                let id = arg_str(args, "id")?;
                let enabled = args.get("enabled").and_then(Value::as_bool).ok_or_else(|| anyhow!("Не указано новое состояние модуля"))?;
                Ok(Value::String(self.set_module_enabled(&id, enabled)?))
            }
            "updateModule" => {
                let id = arg_str(args, "id")?;
                Ok(Value::String(self.update_module_command(&id)?))
            }
            "updateAllModules" => Ok(Value::String(self.update_all_modules()?)),
            "startModule" => {
                let id = arg_str(args, "id")?;
                Ok(Value::String(self.start_module(&id)?))
            }
            "stopModule" => {
                let id = arg_str(args, "id")?;
                Ok(Value::String(self.stop_module(&id)?))
            }
            "checkUpdates" => Ok(Value::String(self.check_updates(false)?)),
            "installHubUpdate" => Ok(Value::String(self.install_hub_update()?)),
            "applyHubUpdate" => Ok(Value::String(self.apply_hub_update()?)),
            "openExternal" => {
                let url = arg_str(args, "url")?;
                open_external(&url)?;
                Ok(Value::Null)
            }
            "openGuide" => Ok(Value::String(self.open_guide()?)),
            "openLogsFolder" => {
                open_folder(&self.paths.logs_dir, "журналы")?;
                Ok(Value::Null)
            }
            "openDataFolder" => {
                open_folder(&self.paths.root, "папку данных")?;
                Ok(Value::Null)
            }
            "openModuleLog" => {
                let id = arg_str(args, "id")?;
                self.require_installed(&id)?;
                let path = self.paths.module_log_file(&id);
                if let Some(parent) = path.parent() {
                    fs::create_dir_all(parent)?;
                }
                if !path.exists() {
                    fs::write(&path, "Журнал модуля пока пуст.\n")?;
                }
                open_path(&path, "журнал модуля")?;
                Ok(Value::Null)
            }
            "openModuleData" => {
                let id = arg_str(args, "id")?;
                self.require_installed(&id)?;
                let dir = self.paths.module_data_dir_for(&id);
                open_folder(&dir, "данные модуля")?;
                Ok(Value::Null)
            }
            "openModuleFolder" => {
                let id = arg_str(args, "id")?;
                self.require_installed(&id)?;
                let dir = self.paths.module_dir(&id);
                open_folder(&dir, "папку модуля")?;
                Ok(Value::Null)
            }
            "window" => {
                let parsed: WindowArgs = serde_json::from_value(args.clone()).context("Не указано действие окна")?;
                match parsed.action.as_str() {
                    "minimize" | "maximize" | "close" | "drag" => {
                        self.events.window(&parsed.action);
                        Ok(Value::Null)
                    }
                    _ => bail!("Неизвестное действие окна"),
                }
            }
            other => bail!("Неизвестная команда: {other}"),
        }
    }

    // -----------------------------------------------------------------------
    // State snapshot
    // -----------------------------------------------------------------------

    fn bootstrap(&self) -> Result<BootstrapState> {
        let config = self.config_snapshot();
        let installed = scan_installed(&self.paths);
        let merged = self.merged_catalog();
        let mut catalog_map: BTreeMap<String, CatalogEntry> = merged.into_iter().map(|entry| (entry.id.clone(), entry)).collect();
        for module in &installed {
            catalog_map
                .entry(module.manifest.id.clone())
                .or_insert_with(|| crate::catalog::entry_from_manifest(&module.manifest));
        }
        let available_updates = self.available_updates.lock().clone();

        let mut modules = Vec::with_capacity(catalog_map.len());
        for entry in catalog_map.values() {
            let installed_module = installed.iter().find(|m| m.manifest.id == entry.id);
            let manifest = installed_module.map(|m| &m.manifest);
            let kind = manifest.map(|m| m.kind.clone()).unwrap_or_else(|| entry.kind_or_program().to_string());
            let installed_here = installed_module.is_some();
            let repo = resolve_repo(&config, manifest, Some(entry)).unwrap_or_default();
            let bundled_available = bundled_bytes(&entry.id).is_some();
            let enabled = installed_here
                && *config.enabled.get(&entry.id).unwrap_or(&(kind == KIND_PROGRAM));
            let compatible = manifest.map(|m| is_compatible(m, HUB_VERSION)).unwrap_or(true);
            let runtime_info = self.runner.runtime_info(&entry.id);
            let last_error = if installed_here { self.runner.last_error(&entry.id) } else { None };
            let status = if !installed_here {
                "notInstalled"
            } else if !compatible {
                "error"
            } else if last_error.is_some() {
                "error"
            } else if kind == KIND_PROGRAM {
                if runtime_info.process == "running" {
                    "running"
                } else if enabled {
                    "installed"
                } else {
                    "disabled"
                }
            } else if enabled {
                "applied"
            } else {
                "installed"
            };
            let installed_version = manifest.map(|m| m.version.clone());
            let latest_version = available_updates
                .get(&entry.id)
                .cloned()
                .or_else(|| installed_version.clone())
                .or_else(|| entry.version.clone());
            let update_available = match (&installed_version, available_updates.get(&entry.id)) {
                (Some(installed_v), Some(latest_v)) => match (Version::parse(installed_v), Version::parse(latest_v)) {
                    (Ok(a), Ok(b)) => b > a,
                    _ => false,
                },
                _ => false,
            };
            let source = if installed_here {
                if repo.is_empty() {
                    if bundled_available { "bundled" } else { "local" }
                } else {
                    "github"
                }
            } else if !entry.repo.is_empty() {
                "github"
            } else if bundled_available {
                "bundled"
            } else {
                "local"
            };
            let elevated = manifest.map(|m| m.uses_elevation()).unwrap_or_else(|| entry.elevated.unwrap_or(false));
            let merged_text = |installed_value: Option<&str>, entry_value: &str| -> String {
                installed_value.filter(|v| !v.trim().is_empty()).unwrap_or(entry_value).to_string()
            };
            modules.push(ModuleView {
                id: entry.id.clone(),
                name: merged_text(manifest.map(|m| m.name.as_str()), &entry.name),
                kind,
                installed_version,
                latest_version,
                summary: merged_text(manifest.map(|m| m.summary.as_str()), &entry.summary),
                description: merged_text(manifest.map(|m| m.description.as_str()), &entry.description),
                author: merged_text(manifest.map(|m| m.author.as_str()), &entry.author),
                category: merged_text(manifest.map(|m| m.category.as_str()), &entry.category),
                icon: merged_text(manifest.map(|m| m.icon.as_str()), &entry.icon),
                accent: merged_text(manifest.map(|m| m.accent.as_str()), &entry.accent),
                repo,
                homepage: merged_text(manifest.map(|m| m.homepage.as_str()), &entry.homepage),
                installed: installed_here,
                bundled_available,
                enabled,
                compatible,
                update_available,
                elevated,
                status: status.to_string(),
                runtime: runtime_info,
                last_error,
                permissions: manifest.map(|m| m.permissions.clone()).unwrap_or_default(),
                timeout_ms: manifest.map(|m| m.timeout()).unwrap_or(120_000),
                installed_at: installed_module.and_then(|m| m.installed_at.clone()),
                source: source.to_string(),
            });
        }

        let hub_update = self.hub_update_view();
        let catalog_status = self.catalog_status.lock().clone();
        let startup_ms = {
            let current = self.startup_ms.load(Ordering::SeqCst);
            if current == 0 {
                let elapsed = self.started_at.elapsed().as_millis().max(1) as u64;
                self.startup_ms.store(elapsed, Ordering::SeqCst);
                elapsed
            } else {
                current
            }
        };
        let last_update_check = config.last_update_check.clone();
        let github_token_set = !config.github_token.is_empty();
        let config_view = Config { github_token: String::new(), ..config };
        Ok(BootstrapState {
            app: AppInfo {
                name: "DopeHub".into(),
                version: HUB_VERSION.into(),
                data_dir: self.paths.root.to_string_lossy().to_string(),
                logs_dir: self.paths.logs_dir.to_string_lossy().to_string(),
                startup_ms,
                platform: format!("{} {}", env::consts::OS, env::consts::ARCH),
            },
            last_update_check,
            config: config_view,
            github_token_set,
            modules,
            hub_update,
            catalog: CatalogView {
                source: catalog_status.source,
                fetched_at: catalog_status.fetched_at,
                error: catalog_status.error,
                remote_count: catalog_status.remote_count,
            },
            update_checking: self.check_lock.load(Ordering::SeqCst),
        })
    }

    fn merged_catalog(&self) -> Vec<CatalogEntry> {
        let mut map: BTreeMap<String, CatalogEntry> = builtin_catalog().into_iter().map(|e| (e.id.clone(), e)).collect();
        for entry in self.catalog_cache.lock().iter() {
            map.insert(entry.id.clone(), entry.clone());
        }
        map.into_values().collect()
    }

    fn catalog_entry(&self, id: &str) -> Option<CatalogEntry> {
        self.merged_catalog().into_iter().find(|entry| entry.id == id)
    }

    fn hub_update_view(&self) -> HubUpdateView {
        let update = self.hub_update.lock().clone();
        let configured = update.configured && !self.config_snapshot().hub_repo.trim().is_empty();
        HubUpdateView {
            configured,
            current_version: HUB_VERSION.into(),
            latest_version: update.latest_version,
            available: update.available,
            notes: update.notes,
            published_at: update.published_at,
            asset_name: update.asset_name,
            size: update.size,
            state: if configured {
                if update.state.is_empty() { "idle".into() } else { update.state }
            } else {
                "disabled".into()
            },
            error: update.error,
            checked_at: update.checked_at,
        }
    }

    // -----------------------------------------------------------------------
    // Settings & catalog
    // -----------------------------------------------------------------------

    fn save_config(&self, patch: ConfigPatch) -> Result<String> {
        let mut next = self.config_snapshot();
        let old_hub_repo = next.hub_repo.clone();
        if let Some(value) = patch.hub_repo {
            next.hub_repo = if value.trim().is_empty() { String::new() } else { normalize_repo(&value)? };
        }
        if let Some(value) = patch.catalog_repo {
            next.catalog_repo = if value.trim().is_empty() { String::new() } else { normalize_repo(&value)? };
        }
        if let Some(value) = patch.catalog_branch {
            validate_branch(&value)?;
            next.catalog_branch = value.trim().to_string();
        }
        if let Some(value) = patch.auto_check_updates {
            next.auto_check_updates = value;
        }
        if let Some(value) = patch.check_interval_hours {
            if !(1..=168).contains(&value) {
                bail!("Интервал проверки должен быть от 1 до 168 часов");
            }
            next.check_interval_hours = value;
        }
        if let Some(value) = patch.auto_update_hub {
            next.auto_update_hub = value;
        }
        if let Some(value) = patch.auto_update_modules {
            next.auto_update_modules = value;
        }
        if let Some(value) = patch.github_token {
            let trimmed = value.trim();
            if trimmed.len() > 512 || trimmed.chars().any(|c| c.is_whitespace() || c.is_control()) {
                bail!("GitHub token должен быть одной строкой без пробелов");
            }
            next.github_token = trimmed.to_string();
        }
        {
            let mut guard = self.config.lock();
            *guard = next.clone();
            self.persist_config(&guard)?;
        }
        if next.hub_repo != old_hub_repo {
            *self.hub_update.lock() = initial_hub_update(&next);
        }
        if next.catalog_repo.is_empty() {
            self.catalog_status.lock().error = None;
        }
        self.events.refresh();
        Ok("Настройки сохранены".into())
    }

    fn refresh_catalog(&self) -> Result<String> {
        let config = self.config_snapshot();
        if config.catalog_repo.trim().is_empty() {
            return Ok("Репозиторий каталога не указан — используется встроенный каталог.".into());
        }
        let github = GitHub::new(Some(&config.github_token));
        let result = github.fetch_catalog(&config.catalog_repo, &config.catalog_branch);
        match result {
            Ok(file) => {
                let fetched_at = Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true);
                let count = file.modules.len();
                let cache = CatalogCache { fetched_at: fetched_at.clone(), modules: file.modules.clone() };
                let bytes = serde_json::to_vec_pretty(&cache)?;
                crate::paths::atomic_write(&self.paths.catalog_cache_file, &bytes)?;
                *self.catalog_cache.lock() = file.modules;
                *self.catalog_status.lock() = CatalogStatus {
                    source: "github".into(),
                    fetched_at: Some(fetched_at),
                    error: None,
                    remote_count: count,
                };
                self.events.refresh();
                Ok(format!("Каталог обновлён: модулей в удалённом каталоге — {count}."))
            }
            Err(error) => {
                let message = format!("{error:#}");
                self.catalog_status.lock().error = Some(message.clone());
                self.events.refresh();
                bail!("Не удалось обновить каталог: {message}")
            }
        }
    }

    // -----------------------------------------------------------------------
    // Module installation / lifecycle
    // -----------------------------------------------------------------------

    fn installed(&self, id: &str) -> Result<Option<crate::package::InstalledModule>> {
        Ok(scan_installed(&self.paths).into_iter().find(|m| m.manifest.id == id))
    }

    fn require_installed(&self, id: &str) -> Result<crate::package::InstalledModule> {
        ensure_valid_id(id)?;
        self.installed(id)?.ok_or_else(|| anyhow!("Модуль не установлен"))
    }

    fn install_module(&self, id: &str) -> Result<String> {
        ensure_valid_id(id)?;
        let entry = self
            .catalog_entry(id)
            .ok_or_else(|| anyhow!("Модуль не найден в каталоге. Обновите каталог или установите его по ссылке на GitHub."))?;
        if !entry.repo.trim().is_empty() {
            let repo = normalize_repo(&entry.repo)?;
            let manifest = self.install_release_internal(&repo, Some(id), None)?;
            return Ok(install_success_message(&manifest, "установлен"));
        }
        if let Some(bytes) = bundled_bytes(id) {
            let manifest = self.install_bytes_internal(bytes, Some(id), None, None, false)?;
            return Ok(install_success_message(&manifest, "установлен из встроенного пакета"));
        }
        bail!("У модуля «{id}» не указан GitHub-репозиторий. Установите его по ссылке owner/repo.")
    }

    fn install_from_repo_command(&self, repo_input: &str) -> Result<String> {
        let repo = normalize_repo(repo_input)?;
        let manifest = self.install_release_internal(&repo, None, None)?;
        Ok(install_success_message(&manifest, "установлен из GitHub"))
    }

    fn release_package(&self, github: &GitHub, release: &ReleaseInfo, expected_id: Option<&str>) -> Result<Vec<u8>> {
        let asset = pick_module_asset(release, expected_id.unwrap_or(""))?;
        let expected = crate::github::fetch_expected_checksum(github, release, &asset.name)?;
        let bytes = github
            .download_asset(&asset.browser_download_url, MAX_PACKAGE_BYTES)
            .with_context(|| format!("Не удалось скачать пакет {}", asset.name))?;
        verify_checksum(&bytes, &expected, &asset.name)?;
        Ok(bytes)
    }

    fn install_release_internal(&self, repo: &str, expected_id: Option<&str>, preloaded_release: Option<&ReleaseInfo>) -> Result<Manifest> {
        let config = self.config_snapshot();
        let github = GitHub::new(Some(&config.github_token));
        let release = match preloaded_release {
            Some(release) => release.clone(),
            None => github.latest_release(repo)?,
        };
        let version = release_version(&release)?;
        let bytes = self.release_package(&github, &release, expected_id)?;
        self.install_bytes_internal(&bytes, expected_id, Some(&version), Some(repo), false)
    }

    fn update_from_release_internal(&self, repo: &str, installed: &crate::package::InstalledModule, release: &ReleaseInfo, version: &Version) -> Result<Manifest> {
        let config = self.config_snapshot();
        let github = GitHub::new(Some(&config.github_token));
        let bytes = self.release_package(&github, release, Some(&installed.manifest.id))?;
        self.install_bytes_internal(&bytes, Some(&installed.manifest.id), Some(version), Some(repo), false)
    }

    fn install_bytes_internal(
        &self,
        bytes: &[u8],
        expected_id: Option<&str>,
        expected_version: Option<&Version>,
        repo_override: Option<&str>,
        silent: bool,
    ) -> Result<Manifest> {
        let _install_guard = self.install_lock.lock();
        let prepared = prepare_package(&self.paths, bytes, expected_id)?;
        let manifest = prepared.manifest.clone();
        let version = manifest.version_parsed()?;
        if let Some(expected) = expected_version {
            if version != *expected {
                prepared.discard();
                bail!(
                    "Версия в module.json ({}) не совпадает с версией релиза ({expected}). Исправьте тег или манифест.",
                    manifest.version
                );
            }
        }
        if !is_compatible(&manifest, HUB_VERSION) {
            prepared.discard();
            bail!(
                "Модуль «{}» требует DopeHub {} или новее. Текущая версия — {HUB_VERSION}. Сначала обновите хаб.",
                manifest.name,
                manifest.min_hub_version.as_deref().unwrap_or("?")
            );
        }

        let id = manifest.id.clone();
        let data_dir = self.paths.module_data_dir_for(&id);
        let log_path = self.paths.module_log_file(&id);
        let existing = self.installed(&id)?;
        let was_enabled = self.config.lock().enabled.get(&id).copied();
        let mut reverted_existing = false;

        if let Some(existing_module) = &existing {
            let existing_kind = existing_module.manifest.kind.clone();
            let existing_enabled = was_enabled.unwrap_or(existing_kind == KIND_PROGRAM);
            if existing_kind == KIND_PROGRAM {
                let _ = self.runner.stop_program(&id);
            } else if existing_enabled {
                let action = if existing_kind == KIND_TWEAK { LifecycleAction::Revert } else { LifecycleAction::Uninstall };
                if let Err(error) = self.runner.run_hook(&existing_module.manifest, action, &existing_module.dir, &data_dir, &log_path) {
                    prepared.discard();
                    let message = format!(
                        "Не удалось отменить предыдущую версию модуля «{}» перед заменой: {error:#}",
                        existing_module.manifest.name
                    );
                    self.runner.set_error(&id, message.clone());
                    self.events.refresh();
                    bail!(message);
                }
                reverted_existing = true;
            }
        }

        let target = self.paths.module_dir(&id);
        let backup = self.paths.modules_dir.join(format!("{id}.backup"));
        if backup.exists() {
            let _ = fs::remove_dir_all(&backup);
        }
        if target.exists() {
            if let Err(error) = fs::rename(&target, &backup) {
                if reverted_existing {
                    self.config.lock().enabled.insert(id.clone(), false);
                    let _ = self.persist_config(&self.config.lock());
                }
                prepared.discard();
                self.events.refresh();
                return Err(error).with_context(|| format!("Не удалось заменить установленный модуль {id}"));
            }
        }
        if let Err(error) = fs::rename(&prepared.staging_dir, &target) {
            if backup.exists() && !target.exists() {
                let _ = fs::rename(&backup, &target);
            }
            if reverted_existing {
                self.config.lock().enabled.insert(id.clone(), false);
                let _ = self.persist_config(&self.config.lock());
            }
            prepared.discard();
            self.events.refresh();
            return Err(error).with_context(|| format!("Не удалось установить модуль {id}"));
        }
        let _ = fs::remove_dir_all(&backup);
        fs::create_dir_all(&data_dir)?;

        {
            let mut config = self.config.lock();
            if let Some(repo) = repo_override {
                config.repo_overrides.insert(id.clone(), normalize_repo(repo)?);
            }
            let enabled = if manifest.kind == KIND_PROGRAM {
                was_enabled.unwrap_or(true)
            } else {
                false
            };
            config.enabled.insert(id.clone(), enabled);
            self.persist_config(&config)?;
        }
        self.available_updates.lock().remove(&id);
        self.runner.clear_error(&id);
        append_hub_log(
            &self.paths,
            &format!("Установлен модуль {id} {version} (kind={}): {}", manifest.kind, if reverted_existing { "предыдущая версия отменена" } else { "новая установка/обновление" }),
        );
        if !silent {
            self.events.refresh();
        }
        Ok(manifest)
    }

    fn uninstall_module(&self, id: &str) -> Result<String> {
        ensure_valid_id(id)?;
        let _install_guard = self.install_lock.lock();
        let installed = self.installed(id)?.ok_or_else(|| anyhow!("Модуль не установлен"))?;
        let data_dir = self.paths.module_data_dir_for(id);
        let log_path = self.paths.module_log_file(id);
        let enabled = self.config.lock().enabled.get(id).copied().unwrap_or(installed.manifest.kind == KIND_PROGRAM);
        if installed.manifest.kind == KIND_PROGRAM {
            let _ = self.runner.stop_program(id);
        } else if enabled {
            let action = if installed.manifest.kind == KIND_TWEAK { LifecycleAction::Revert } else { LifecycleAction::Uninstall };
            if let Err(error) = self.runner.run_hook(&installed.manifest, action, &installed.dir, &data_dir, &log_path) {
                let message = format!("Не удалось отменить изменения перед удалением модуля «{}»: {error:#}", installed.manifest.name);
                self.runner.set_error(id, message.clone());
                self.events.refresh();
                bail!(message);
            }
        }
        let target = self.paths.module_dir(id);
        if target.exists() {
            fs::remove_dir_all(&target).with_context(|| format!("Не удалось удалить файлы модуля {}", installed.manifest.name))?;
        }
        let _ = fs::remove_dir_all(&data_dir);
        {
            let mut config = self.config.lock();
            config.enabled.remove(id);
            config.repo_overrides.remove(id);
            self.persist_config(&config)?;
        }
        self.available_updates.lock().remove(id);
        self.runner.clear_error(id);
        self.events.refresh();
        Ok(format!("Модуль «{}» удалён", installed.manifest.name))
    }

    fn set_module_enabled(&self, id: &str, enabled: bool) -> Result<String> {
        let _install_guard = self.install_lock.lock();
        let installed = self.require_installed(id)?;
        if enabled && !is_compatible(&installed.manifest, HUB_VERSION) {
            bail!(
                "Модуль требует DopeHub {} или новее. Текущая версия — {HUB_VERSION}.",
                installed.manifest.min_hub_version.as_deref().unwrap_or("?")
            );
        }
        let kind = installed.manifest.kind.as_str();
        let current = self.config.lock().enabled.get(id).copied().unwrap_or(kind == KIND_PROGRAM);

        if kind == KIND_PROGRAM {
            if !enabled {
                let _ = self.runner.stop_program(id);
            }
            {
                let mut config = self.config.lock();
                config.enabled.insert(id.to_string(), enabled);
                self.persist_config(&config)?;
            }
            self.runner.clear_error(id);
            self.events.refresh();
            return Ok(if enabled {
                format!("Модуль «{}» включён", installed.manifest.name)
            } else {
                format!("Модуль «{}» отключён", installed.manifest.name)
            });
        }

        if enabled == current {
            if self.runner.last_error(id).is_some() {
                self.runner.clear_error(id);
                self.events.refresh();
            }
            return Ok(match (kind, enabled) {
                (KIND_TWEAK, true) => "Твик уже применён".into(),
                (KIND_TWEAK, false) => "Твик уже отменён".into(),
                (KIND_DRIVER, true) => "Драйвер уже установлен".into(),
                _ => "Драйвер уже удалён".into(),
            });
        }

        let action = match (kind, enabled) {
            (KIND_TWEAK, true) => LifecycleAction::Apply,
            (KIND_TWEAK, false) => LifecycleAction::Revert,
            (KIND_DRIVER, true) => LifecycleAction::Install,
            (KIND_DRIVER, false) => LifecycleAction::Uninstall,
            _ => bail!("Неподдерживаемый тип модуля"),
        };
        let data_dir = self.paths.module_data_dir_for(id);
        let log_path = self.paths.module_log_file(id);
        match self.runner.run_hook(&installed.manifest, action, &installed.dir, &data_dir, &log_path) {
            Ok(output) => {
                {
                    let mut config = self.config.lock();
                    config.enabled.insert(id.to_string(), enabled);
                    self.persist_config(&config)?;
                }
                self.runner.clear_error(id);
                self.events.refresh();
                let base = match (kind, enabled) {
                    (KIND_TWEAK, true) => "Твик применён",
                    (KIND_TWEAK, false) => "Твик отменён",
                    (KIND_DRIVER, true) => "Драйвер установлен",
                    _ => "Драйвер удалён",
                };
                Ok(if output.trim().is_empty() { base.to_string() } else { format!("{base}: {}", output.trim()) })
            }
            Err(error) => {
                let message = format!("{error:#}");
                self.runner.set_error(id, message.clone());
                self.events.refresh();
                Err(anyhow!(message))
            }
        }
    }

    fn start_module(&self, id: &str) -> Result<String> {
        let installed = self.require_installed(id)?;
        if installed.manifest.kind != KIND_PROGRAM {
            bail!("Запускать можно только модули вида program. Твики применяются, а драйверы устанавливаются соответствующими кнопками.");
        }
        if !is_compatible(&installed.manifest, HUB_VERSION) {
            bail!("Модуль несовместим с текущей версией DopeHub.");
        }
        if !self.config.lock().enabled.get(id).copied().unwrap_or(true) {
            bail!("Модуль отключён. Включите его, чтобы запустить.");
        }
        let data_dir = self.paths.module_data_dir_for(id);
        let log_path = self.paths.module_log_file(id);
        match self.runner.launch_program(&installed.manifest, &installed.dir, &data_dir, &log_path) {
            Ok(message) => {
                self.runner.clear_error(id);
                self.events.refresh();
                Ok(message)
            }
            Err(error) => {
                let message = format!("{error:#}");
                self.runner.set_error(id, message.clone());
                self.events.refresh();
                Err(anyhow!(message))
            }
        }
    }

    fn stop_module(&self, id: &str) -> Result<String> {
        let installed = self.require_installed(id)?;
        if installed.manifest.kind != KIND_PROGRAM {
            bail!("Останавливать можно только программы.");
        }
        let stopped = self.runner.stop_program(id)?;
        if stopped {
            self.runner.clear_error(id);
            self.events.refresh();
            Ok(format!("Модуль «{}» остановлен", installed.manifest.name))
        } else {
            Ok(format!("Модуль «{}» не запущен", installed.manifest.name))
        }
    }

    // -----------------------------------------------------------------------
    // Updates
    // -----------------------------------------------------------------------

    fn resolve_repo(&self, id: &str) -> Option<String> {
        let config = self.config_snapshot();
        let installed = self.installed(id).ok().flatten();
        let catalog = self.catalog_entry(id);
        let manifest = installed.as_ref().map(|m| &m.manifest);
        resolve_repo(&config, manifest, catalog.as_ref())
    }

    fn update_module_command(&self, id: &str) -> Result<String> {
        ensure_valid_id(id)?;
        let installed = self.require_installed(id)?;
        let current = installed.manifest.version_parsed()?;
        let repo = self
            .resolve_repo(id)
            .ok_or_else(|| anyhow!("У модуля не указан GitHub-репозиторий. Добавьте repo в module.json или установите модуль по ссылке owner/repo."))?;
        let config = self.config_snapshot();
        let github = GitHub::new(Some(&config.github_token));
        let release = github.latest_release(&repo)?;
        let version = release_version(&release)?;
        if version <= current {
            self.available_updates.lock().remove(id);
            self.events.refresh();
            return Ok(format!("У модуля «{}» уже последняя версия ({current})", installed.manifest.name));
        }
        let before = current.to_string();
        let was_enabled = config.enabled.get(id).copied().unwrap_or(installed.manifest.kind == KIND_PROGRAM);
        let kind = installed.manifest.kind.clone();
        let manifest = self.update_from_release_internal(&repo, &installed, &release, &version)?;
        let mut message = format!("Модуль «{}» обновлён: {before} → {}", manifest.name, manifest.version);
        if kind == KIND_PROGRAM {
            if was_enabled && self.runner.runtime_info(id).process != "running" {
                // If it was running before the update it was stopped by install; tell the user.
                message.push_str(". Если программа была запущена, запустите её снова");
            }
        } else if was_enabled {
            message.push_str(". Предыдущая версия отменена; примените новую версию заново");
        }
        Ok(message)
    }

    fn update_all_modules(&self) -> Result<String> {
        let ids: Vec<String> = self.available_updates.lock().keys().cloned().collect();
        if ids.is_empty() {
            return Ok("Доступных обновлений модулей нет. Сначала проверьте обновления.".into());
        }
        let mut updated = 0usize;
        let mut errors = Vec::new();
        for id in ids {
            match self.update_module_command(&id) {
                Ok(_) => updated += 1,
                Err(error) => errors.push(format!("{id}: {error:#}")),
            }
        }
        self.events.refresh();
        if errors.is_empty() {
            Ok(format!("Обновлено модулей: {updated}."))
        } else {
            for error in &errors {
                append_hub_log(&self.paths, &format!("Ошибка массового обновления: {error}"));
            }
            if updated == 0 {
                bail!("Не удалось обновить модули: {}", errors.join("; "));
            }
            Ok(format!("Обновлено модулей: {updated}. Не удалось: {}.", errors.len()))
        }
    }

    fn check_updates(&self, automatic: bool) -> Result<String> {
        if self.check_lock.compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst).is_err() {
            return Ok("Проверка обновлений уже выполняется.".into());
        }
        let result = self.check_updates_inner(automatic);
        self.check_lock.store(false, Ordering::SeqCst);
        self.events.refresh();
        result
    }

    fn check_updates_inner(&self, automatic: bool) -> Result<String> {
        let config = self.config_snapshot();
        let github = GitHub::new(Some(&config.github_token));
        let mut checked_ok = 0usize;
        let mut attempted = 0usize;
        let mut errors: Vec<String> = Vec::new();
        let mut auto_updated = 0usize;
        let mut available_modules = 0usize;
        let now = Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true);
        let mut hub_available_now = false;

        if config.hub_repo.trim().is_empty() {
            *self.hub_update.lock() = HubUpdateRuntime::disabled();
        } else {
            attempted += 1;
            let current = Version::parse(HUB_VERSION).context("Некорректная версия хаба")?;
            let hub_result = normalize_repo(&config.hub_repo).and_then(|repo| -> Result<(HubUpdateRuntime, bool)> {
                let release = github.latest_release(&repo)?;
                let version = release_version(&release)?;
                let asset = pick_hub_asset(&release)?;
                let checksum_asset = find_checksum_asset(&release);
                let available = version > current;
                let runtime = HubUpdateRuntime {
                    configured: true,
                    state: if available { "available".into() } else { "up_to_date".into() },
                    latest_version: Some(version.to_string()),
                    available,
                    notes: release.body.as_deref().map(|b| truncate(b, 4000)),
                    published_at: release.published_at.clone(),
                    asset_name: Some(asset.name.clone()),
                    download_url: Some(asset.browser_download_url.clone()),
                    checksum_url: checksum_asset.map(|a| a.browser_download_url.clone()),
                    size: Some(asset.size),
                    ready_path: None,
                    error: None,
                    checked_at: Some(now.clone()),
                };
                Ok((runtime, available))
            });
            match hub_result {
                Ok((runtime, available)) => {
                    checked_ok += 1;
                    hub_available_now = available;
                    let mut guard = self.hub_update.lock();
                    let existing_ready = guard.state == "ready" && guard.ready_path.as_ref().is_some_and(|p| p.exists());
                    if !existing_ready {
                        *guard = runtime;
                    }
                }
                Err(error) => {
                    let message = format!("{error:#}");
                    errors.push(format!("хаб: {message}"));
                    let mut guard = self.hub_update.lock();
                    if guard.state != "ready" || guard.ready_path.as_ref().is_none_or(|p| !p.exists()) {
                        *guard = HubUpdateRuntime {
                            configured: true,
                            state: "error".into(),
                            error: Some(message),
                            checked_at: Some(now.clone()),
                            ..HubUpdateRuntime::default()
                        };
                    }
                }
            }
        }

        let installed = scan_installed(&self.paths);
        let catalog = self.merged_catalog();
        for module in &installed {
            let id = &module.manifest.id;
            let Some(repo) = resolve_repo(&config, Some(&module.manifest), catalog.iter().find(|e| &e.id == id)) else {
                continue;
            };
            attempted += 1;
            let current = match module.manifest.version_parsed() {
                Ok(version) => version,
                Err(error) => {
                    errors.push(format!("{id}: {error:#}"));
                    continue;
                }
            };
            let release = match github.latest_release(&repo) {
                Ok(release) => release,
                Err(error) => {
                    errors.push(format!("{}: {error:#}", module.manifest.name));
                    continue;
                }
            };
            let version = match release_version(&release) {
                Ok(version) => version,
                Err(error) => {
                    errors.push(format!("{}: {error:#}", module.manifest.name));
                    continue;
                }
            };
            checked_ok += 1;
            if version > current {
                let enabled = config.enabled.get(id).copied().unwrap_or(module.manifest.kind == KIND_PROGRAM);
                // Never run hooks of an applied tweak/driver automatically: they may
                // require UAC and change Windows. Such updates stay available manually.
                let may_auto_apply = module.manifest.kind == KIND_PROGRAM || !enabled;
                if config.auto_update_modules && may_auto_apply {
                    match self.update_from_release_internal(&repo, module, &release, &version) {
                        Ok(manifest) => {
                            auto_updated += 1;
                            self.events.toast(
                                "success",
                                "Модуль обновлён",
                                format!("{} обновлён до версии {}", manifest.name, manifest.version),
                            );
                        }
                        Err(error) => errors.push(format!("{}: {error:#}", module.manifest.name)),
                    }
                } else {
                    self.available_updates.lock().insert(id.clone(), version.to_string());
                    available_modules += 1;
                }
            } else {
                self.available_updates.lock().remove(id);
            }
        }

        {
            let mut guard = self.config.lock();
            guard.last_update_check = Some(now);
            self.persist_config(&guard)?;
        }

        if automatic && hub_available_now && config.auto_update_hub && self.hub_update.lock().state == "available" {
            match self.install_hub_update_inner() {
                Ok(_) => match self.apply_hub_update_inner() {
                    Ok(_) => {}
                    Err(error) => {
                        let message = format!("{error:#}");
                        self.set_hub_download_error(message.clone());
                        errors.push(format!("хаб: {message}"));
                    }
                },
                Err(error) => {
                    let message = format!("{error:#}");
                    self.set_hub_download_error(message.clone());
                    errors.push(format!("хаб: {message}"));
                }
            }
        }

        for error in &errors {
            append_hub_log(&self.paths, &format!("Проверка обновлений: {error}"));
        }
        if attempted == 0 {
            return Ok("GitHub-репозитории не настроены — проверять нечего. Укажите репозитории в настройках.".into());
        }
        if checked_ok == 0 {
            bail!("Не удалось проверить обновления: {}", errors.first().cloned().unwrap_or_else(|| "неизвестная ошибка".into()));
        }
        let total_available = available_modules + usize::from(hub_available_now && !(automatic && config.auto_update_hub));
        let mut parts = vec![format!("Проверка завершена. Доступно обновлений: {total_available}.")];
        if auto_updated > 0 {
            parts.push(format!("Автоматически обновлено модулей: {auto_updated}."));
        }
        if available_modules > 0 {
            parts.push("Активные твики и драйверы обновляются вручную — откройте «Обновления».".into());
        }
        if !errors.is_empty() {
            parts.push(format!("Не удалось проверить источников: {}.", errors.len()));
        }
        Ok(parts.join(" "))
    }

    fn set_hub_download_error(&self, message: String) {
        let mut guard = self.hub_update.lock();
        let has_candidate = guard.latest_version.is_some() && guard.download_url.is_some();
        if guard.state != "ready" {
            guard.state = "error".into();
            guard.error = Some(message);
            guard.available = has_candidate;
        }
    }

    fn install_hub_update(&self) -> Result<String> {
        self.install_hub_update_inner()
    }

    fn install_hub_update_inner(&self) -> Result<String> {
        let _guard = self.install_lock.lock();
        let (latest, asset_name, download_url, checksum_url, ready_path, existing_state) = {
            let guard = self.hub_update.lock();
            (
                guard.latest_version.clone(),
                guard.asset_name.clone(),
                guard.download_url.clone(),
                guard.checksum_url.clone(),
                guard.ready_path.clone(),
                guard.state.clone(),
            )
        };
        if existing_state == "ready" {
            if let Some(path) = &ready_path {
                if path.is_file() {
                    return Ok("Обновление уже скачано и проверено.".into());
                }
            }
        }
        let latest = latest.ok_or_else(|| anyhow!("Сначала проверьте обновления — подходящий релиз не найден."))?;
        let asset_name = asset_name.ok_or_else(|| anyhow!("В релизе не найден DopeHub.exe."))?;
        let download_url = download_url.ok_or_else(|| anyhow!("Не указан адрес загрузки обновления."))?;
        let checksum_url = checksum_url.ok_or_else(|| {
            let message = "В релизе нет SHA256SUMS.txt — обновление хаба отклонено. Добавьте контрольные суммы в релиз.".to_string();
            self.set_hub_download_error(message.clone());
            anyhow!(message)
        })?;

        {
            let mut guard = self.hub_update.lock();
            guard.state = "downloading".into();
            guard.error = None;
            guard.available = true;
            guard.latest_version = Some(latest.clone());
        }
        self.events.refresh();

        let config = self.config_snapshot();
        let github = GitHub::new(Some(&config.github_token));
        let download = (|| -> Result<String> {
            let checksum_bytes = github
                .download_asset(&checksum_url, MAX_TEXT_ASSET_BYTES)
                .context("Не удалось скачать SHA256SUMS.txt обновления")?;
            let checksum_text = String::from_utf8_lossy(&checksum_bytes);
            let expected = crate::github::checksum_for(&checksum_text, &asset_name)
                .ok_or_else(|| anyhow!("В SHA256SUMS.txt нет контрольной суммы для {asset_name}."))?;
            let bytes = github.download_asset(&download_url, MAX_HUB_BYTES).context("Не удалось скачать DopeHub.exe")?;
            verify_checksum(&bytes, &expected, &asset_name)?;
            let path = write_temp_file(&self.paths.updates_dir, "DopeHub-update.exe", &bytes)?;
            let mut guard = self.hub_update.lock();
            guard.state = "ready".into();
            guard.ready_path = Some(path);
            guard.error = None;
            guard.checked_at = Some(Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true));
            Ok(format!("Обновление {latest} скачано и проверено. Перезапустите DopeHub, чтобы применить его."))
        })();
        if let Err(error) = &download {
            self.set_hub_download_error(format!("{error:#}"));
        }
        self.events.refresh();
        download.map_err(|error| anyhow!("{error:#}"))
    }

    fn apply_hub_update(&self) -> Result<String> {
        self.apply_hub_update_inner()
    }

    fn apply_hub_update_inner(&self) -> Result<String> {
        let ready_path = {
            let guard = self.hub_update.lock();
            if guard.state != "ready" {
                bail!("Сначала скачайте обновление.");
            }
            guard.ready_path.clone().ok_or_else(|| anyhow!("Файл обновления не найден. Скачайте обновление заново."))?
        };
        if !ready_path.is_file() {
            bail!("Файл обновления не найден. Скачайте обновление заново.");
        }
        let target = env::current_exe().context("Не удалось определить путь к DopeHub.exe")?;
        if target
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.eq_ignore_ascii_case("DopeHub-update.exe"))
        {
            bail!("Обновление нужно запускать из установленного DopeHub.exe, а не из загруженного файла.");
        }
        let mut command = Command::new(&ready_path);
        command
            .arg("--apply-update")
            .arg("--pid")
            .arg(std::process::id().to_string())
            .arg("--target")
            .arg(&target)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x0800_0000);
        }
        command.spawn().context("Не удалось запустить помощник обновления")?;
        self.exit_requested.store(true, Ordering::SeqCst);
        self.hub_update.lock().error = None;
        Ok("Перезапуск DopeHub для применения обновления…".into())
    }

    // -----------------------------------------------------------------------
    // Misc helpers
    // -----------------------------------------------------------------------

    fn open_guide(&self) -> Result<String> {
        let dir = &self.paths.guide_dir;
        fs::create_dir_all(dir)?;
        let path = dir.join("MODULE_GUIDE.md");
        if fs::read_to_string(&path).ok().as_deref() != Some(GUIDE_TEXT) {
            fs::write(&path, GUIDE_TEXT.as_bytes())?;
        }
        open_path(&path, "руководство по модулям")?;
        Ok(path.to_string_lossy().to_string())
    }

    pub fn shutdown(&self) {
        self.runner.shutdown();
    }

    pub fn notify(&self, level: &str, title: impl Into<String>, body: impl Into<String>) {
        self.events.toast(level, title, body);
    }

    /// Checks for hub and module updates from the tray menu without blocking
    /// the window event loop.
    pub fn check_updates_from_tray(self: &Arc<Self>) {
        let service = self.clone();
        let _ = thread::Builder::new().name("dopehub-tray-check".into()).spawn(move || {
            match service.check_updates(false) {
                Ok(message) => service.events.toast("info", "Проверка обновлений", message),
                Err(error) => service
                    .events
                    .toast("warning", "Не удалось проверить обновления", format!("{error:#}")),
            }
        });
    }
}

// ---------------------------------------------------------------------------
// Free helpers
// ---------------------------------------------------------------------------

fn install_success_message(manifest: &Manifest, verb: &str) -> String {
    let mut message = format!("Модуль «{}» {verb}", manifest.name);
    if manifest.kind == KIND_TWEAK {
        message.push_str(". Твик установлен, но ещё не применён — нажмите «Применить».");
    } else if manifest.kind == KIND_DRIVER {
        message.push_str(". Файлы драйвера установлены; нажмите «Установить драйвер» для регистрации в Windows.");
    }
    message
}

fn initial_hub_update(config: &Config) -> HubUpdateRuntime {
    if config.hub_repo.trim().is_empty() {
        HubUpdateRuntime::disabled()
    } else {
        HubUpdateRuntime::idle()
    }
}

fn load_config(paths: &AppPaths) -> Config {
    let Ok(bytes) = fs::read(&paths.config_file) else {
        return Config::default();
    };
    match serde_json::from_slice::<Config>(&bytes) {
        Ok(mut config) => {
            if let Ok(normalized) = normalize_repo(&config.hub_repo) {
                config.hub_repo = normalized;
            } else {
                config.hub_repo.clear();
            }
            if let Ok(normalized) = normalize_repo(&config.catalog_repo) {
                config.catalog_repo = normalized;
            } else {
                config.catalog_repo.clear();
            }
            if validate_branch(&config.catalog_branch).is_err() {
                config.catalog_branch = "main".into();
            }
            config
        }
        Err(error) => {
            append_hub_log(paths, &format!("config.json повреждён ({error}); используются настройки по умолчанию"));
            let backup = paths.config_file.with_extension(format!("broken-{}.json", unix_millis_now()));
            let _ = fs::copy(&paths.config_file, backup);
            Config::default()
        }
    }
}

fn load_catalog_cache(paths: &AppPaths) -> (Vec<CatalogEntry>, CatalogStatus) {
    let empty = || CatalogStatus { source: "builtin".into(), fetched_at: None, error: None, remote_count: 0 };
    let Ok(bytes) = fs::read(&paths.catalog_cache_file) else {
        return (Vec::new(), empty());
    };
    let parsed: std::result::Result<CatalogCache, _> = serde_json::from_slice(&bytes);
    let Ok(cache) = parsed else {
        return (Vec::new(), empty());
    };
    let validated = validate_catalog_file(CatalogFile { schema_version: HUB_SCHEMA_VERSION, modules: cache.modules });
    match validated {
        Ok(file) => {
            let status = CatalogStatus {
                source: "cache".into(),
                fetched_at: Some(cache.fetched_at),
                error: None,
                remote_count: file.modules.len(),
            };
            (file.modules, status)
        }
        Err(error) => {
            append_hub_log(paths, &format!("Кэш каталога проигнорирован: {error:#}"));
            (Vec::new(), empty())
        }
    }
}

fn resolve_repo(config: &Config, manifest: Option<&Manifest>, catalog: Option<&CatalogEntry>) -> Option<String> {
    let id = manifest.map(|m| m.id.as_str()).or_else(|| catalog.map(|e| e.id.as_str())).unwrap_or("");
    let candidates = [
        config.repo_overrides.get(id).cloned().unwrap_or_default(),
        manifest.map(|m| m.repo.clone()).unwrap_or_default(),
        catalog.map(|e| e.repo.clone()).unwrap_or_default(),
    ];
    for candidate in candidates {
        if !candidate.trim().is_empty() {
            if let Ok(normalized) = normalize_repo(&candidate) {
                return Some(normalized);
            }
        }
    }
    None
}

fn arg_str(args: &Value, key: &str) -> Result<String> {
    args.get(key)
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| anyhow!("Не передан обязательный параметр «{key}»"))
}

fn ensure_valid_id(id: &str) -> Result<()> {
    if validate_module_id(id) {
        Ok(())
    } else {
        bail!("Некорректный идентификатор модуля")
    }
}

fn truncate(value: &str, max_chars: usize) -> String {
    if value.chars().count() <= max_chars {
        value.to_string()
    } else {
        let mut clipped: String = value.chars().take(max_chars.saturating_sub(1)).collect();
        clipped.push('…');
        clipped
    }
}

fn open_external(url: &str) -> Result<()> {
    let url = url.trim();
    if url.len() > 2_000 || !(url.starts_with("https://") || url.starts_with("http://")) || url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        bail!("Недопустимая ссылка");
    }
    open::that(url).context("Не удалось открыть ссылку в браузере")?;
    Ok(())
}

fn open_folder(path: &std::path::Path, what: &str) -> Result<()> {
    fs::create_dir_all(path)?;
    open::that(path).with_context(|| format!("Не удалось открыть {what}"))?;
    Ok(())
}

fn open_path(path: &std::path::Path, what: &str) -> Result<()> {
    open::that(path).with_context(|| format!("Не удалось открыть {what}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::io::{Cursor, Read, Write};
    use std::net::TcpListener;
    use serde_json::json;
    use tempfile::TempDir;
    use zip::write::SimpleFileOptions;

    struct MockServer {
        addr: std::net::SocketAddr,
        routes: Arc<Mutex<HashMap<String, (u16, String, Vec<u8>)>>>,
        stop: Arc<AtomicBool>,
    }

    impl MockServer {
        fn start() -> Self {
            let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock server");
            listener.set_nonblocking(true).expect("nonblocking listener");
            let addr = listener.local_addr().expect("mock server addr");
            let routes: Arc<Mutex<HashMap<String, (u16, String, Vec<u8>)>>> = Arc::new(Mutex::new(HashMap::new()));
            let stop = Arc::new(AtomicBool::new(false));
            let routes_thread = routes.clone();
            let stop_thread = stop.clone();
            thread::spawn(move || {
                while !stop_thread.load(Ordering::SeqCst) {
                    match listener.accept() {
                        Ok((stream, _)) => {
                            let routes = routes_thread.clone();
                            thread::spawn(move || serve_connection(stream, routes));
                        }
                        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => thread::sleep(Duration::from_millis(8)),
                        Err(_) => break,
                    }
                }
            });
            Self { addr, routes, stop }
        }

        fn url(&self, path: &str) -> String {
            format!("http://{}{path}", self.addr)
        }

        fn route(&self, path: &str, status: u16, content_type: &str, body: Vec<u8>) {
            self.routes.lock().insert(path.to_string(), (status, content_type.to_string(), body));
        }
    }

    impl Drop for MockServer {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::SeqCst);
        }
    }

    fn serve_connection(mut stream: std::net::TcpStream, routes: Arc<Mutex<HashMap<String, (u16, String, Vec<u8>)>>>) {
        let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
        let mut buffer = Vec::new();
        let mut chunk = [0u8; 2048];
        loop {
            match stream.read(&mut chunk) {
                Ok(0) => break,
                Ok(read) => {
                    buffer.extend_from_slice(&chunk[..read]);
                    if buffer.windows(4).any(|window| window == b"\r\n\r\n") || buffer.len() > 64 * 1024 {
                        break;
                    }
                }
                Err(_) => break,
            }
        }
        let request_line = String::from_utf8_lossy(&buffer).lines().next().unwrap_or("").to_string();
        let path = request_line.split_whitespace().nth(1).unwrap_or("/").split('?').next().unwrap_or("/").to_string();
        let (status, content_type, body) = routes.lock().get(&path).cloned().unwrap_or_else(|| (404, "text/plain".into(), b"not found".to_vec()));
        let header = format!(
            "HTTP/1.1 {status} {}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            if status == 200 { "OK" } else { "Error" },
            body.len()
        );
        let _ = stream.write_all(header.as_bytes());
        let _ = stream.write_all(&body);
        let _ = stream.flush();
    }

    fn zip_package(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut cursor = Cursor::new(Vec::new());
        {
            let mut writer = zip::ZipWriter::new(&mut cursor);
            for (name, data) in entries {
                writer.start_file(*name, SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated)).unwrap();
                writer.write_all(data).unwrap();
            }
            writer.finish().unwrap();
        }
        cursor.into_inner()
    }

    fn tweak_scripts(version: &str) -> String {
        format!(
            r#"
const fs = require('node:fs'), path = require('node:path');
const action = process.argv[2];
const dir = process.env.DOPE_HUB_DATA_DIR;
fs.mkdirSync(dir, {{ recursive: true }});
const stateFile = path.join(dir, 'state.json');
const historyFile = path.join(dir, 'history.log');
fs.appendFileSync(historyFile, action + ' {version}\n');
fs.writeFileSync(stateFile, JSON.stringify({{ action, version: '{version}' }}));
console.log('{version} ' + action + ' done');
"#,
            version = version
        )
    }

    fn driver_scripts(version: &str) -> String {
        format!(
            r#"
const fs = require('node:fs'), path = require('node:path');
const action = process.argv[2];
const dir = process.env.DOPE_HUB_DATA_DIR;
fs.mkdirSync(dir, {{ recursive: true }});
fs.writeFileSync(path.join(dir, 'driver.json'), JSON.stringify({{ installed: action === 'install', version: '{version}' }}));
console.log('driver {version} ' + action + ' done');
"#,
            version = version
        )
    }

    fn test_package(id: &str, kind: &str, version: &str) -> Vec<u8> {
        let manifest = match kind {
            KIND_PROGRAM => json!({
                "schemaVersion": 2, "id": id, "name": "Test Program", "version": version, "kind": "program",
                "summary": "Mock external program", "repo": format!("example/{}", id.rsplit('.').next().unwrap()),
                "run": { "command": "node", "args": ["-e", "setTimeout(() => {}, 30000)"] }
            }),
            KIND_TWEAK => json!({
                "schemaVersion": 2, "id": id, "name": "Test Tweak", "version": version, "kind": "tweak",
                "summary": "Mock Windows tweak", "repo": format!("example/{}", id.rsplit('.').next().unwrap()),
                "apply": { "command": "node", "args": ["hooks.cjs", "apply"] },
                "revert": { "command": "node", "args": ["hooks.cjs", "revert"] }
            }),
            _ => json!({
                "schemaVersion": 2, "id": id, "name": "Test Driver", "version": version, "kind": "driver",
                "summary": "Mock driver", "repo": format!("example/{}", id.rsplit('.').next().unwrap()),
                "install": { "command": "node", "args": ["hooks.cjs", "install"], "elevation": "none" },
                "uninstall": { "command": "node", "args": ["hooks.cjs", "uninstall"], "elevation": "none" }
            }),
        };
        let manifest_text = manifest.to_string();
        let script = if kind == KIND_DRIVER { driver_scripts(version) } else if kind == KIND_TWEAK { tweak_scripts(version) } else { String::new() };
        let mut entries: Vec<(&str, &[u8])> = vec![("module.json", manifest_text.as_bytes())];
        if !script.is_empty() {
            entries.push(("hooks.cjs", script.as_bytes()));
        }
        zip_package(&entries)
    }

    fn publish_release(server: &MockServer, repo: &str, id: &str, version: &str, package: &[u8], bad_checksum: bool) {
        let suffix = id.rsplit('.').next().unwrap();
        let asset_name = format!("{id}-{version}.dhmod");
        let download_path = format!("/downloads/{suffix}/{asset_name}");
        let checksum_path = format!("/downloads/{suffix}/SHA256SUMS.txt");
        let checksum = if bad_checksum { "0".repeat(64) } else { crate::github::sha256_hex(package) };
        server.route(&download_path, 200, "application/octet-stream", package.to_vec());
        server.route(&checksum_path, 200, "text/plain", format!("{checksum} *{asset_name}\n").into_bytes());
        let release = json!({
            "tag_name": format!("v{version}"),
            "name": format!("Release {version}"),
            "body": format!("Changes in {version}"),
            "published_at": "2026-12-28T10:00:00Z",
            "assets": [
                { "name": asset_name, "browser_download_url": server.url(&download_path), "size": package.len() },
                { "name": "SHA256SUMS.txt", "browser_download_url": server.url(&checksum_path), "size": 80 }
            ]
        });
        server.route(&format!("/repos/{repo}/releases/latest"), 200, "application/json", serde_json::to_vec(&release).unwrap());
    }

    fn remote_catalog() -> Value {
        json!({
            "schemaVersion": 2,
            "modules": [
                { "id": "com.example.program", "name": "Test Program", "version": "1.0.0", "kind": "program", "summary": "Program", "repo": "example/program", "icon": "app-window", "accent": "#7DD3FC" },
                { "id": "com.example.tweak", "name": "Test Tweak", "version": "1.0.0", "kind": "tweak", "summary": "Tweak", "repo": "example/tweak", "icon": "sliders", "accent": "#F6B44B" },
                { "id": "com.example.driver", "name": "Test Driver", "version": "1.0.0", "kind": "driver", "summary": "Driver", "repo": "example/driver", "icon": "cpu", "accent": "#A78BFA", "elevated": true }
            ]
        })
    }

    #[test]
    fn end_to_end_external_modules_flow() {
        let sandbox = TempDir::new().unwrap();
        let paths = Arc::new(AppPaths::from_root(sandbox.path().join("hub-data")));
        let server = MockServer::start();
        std::env::set_var("DOPE_HUB_GITHUB_API", server.url(""));
        std::env::set_var("DOPE_HUB_RAW_BASE", server.url("/raw"));

        let service = HubService::new(paths.clone(), EventSink::new(|_| {}), Instant::now()).expect("service starts");
        service
            .save_config(ConfigPatch {
                hub_repo: Some(String::new()),
                catalog_repo: Some(String::new()),
                auto_update_modules: Some(false),
                ..ConfigPatch::default()
            })
            .unwrap();

        // Bundled demos are real external module kinds: a program and a reversible tweak.
        let initial = service.bootstrap().unwrap();
        assert_eq!(initial.modules.len(), 2);
        let demo_clock = initial.modules.iter().find(|m| m.id == "com.dopehub.clock").unwrap();
        let demo_tweak = initial.modules.iter().find(|m| m.id == "com.dopehub.file-extensions").unwrap();
        assert_eq!(demo_clock.kind, "program");
        assert!(demo_clock.installed && demo_clock.enabled && demo_clock.status == "installed");
        assert_eq!(demo_tweak.kind, "tweak");
        assert!(demo_tweak.installed && !demo_tweak.enabled && demo_tweak.status == "installed");
        // Remove seeded demos so they do not contact the mock server when their GitHub repos are configured.
        service.uninstall_module("com.dopehub.clock").unwrap();
        service.uninstall_module("com.dopehub.file-extensions").unwrap();

        server.route("/raw/example/catalog/main/catalog.json", 200, "application/json", serde_json::to_vec(&remote_catalog()).unwrap());
        let program_v1 = test_package("com.example.program", KIND_PROGRAM, "1.0.0");
        let tweak_v1 = test_package("com.example.tweak", KIND_TWEAK, "1.0.0");
        let driver_v1 = test_package("com.example.driver", KIND_DRIVER, "1.0.0");
        publish_release(&server, "example/program", "com.example.program", "1.0.0", &program_v1, false);
        publish_release(&server, "example/tweak", "com.example.tweak", "1.0.0", &tweak_v1, false);
        publish_release(&server, "example/driver", "com.example.driver", "1.0.0", &driver_v1, false);

        service
            .save_config(ConfigPatch { catalog_repo: Some("example/catalog".into()), catalog_branch: Some("main".into()), ..ConfigPatch::default() })
            .unwrap();
        assert!(service.refresh_catalog().unwrap().contains("3"));
        let state = service.bootstrap().unwrap();
        let kinds: Vec<(String, String)> = state.modules.iter().map(|m| (m.id.clone(), m.kind.clone())).collect();
        assert!(kinds.contains(&("com.example.tweak".into(), "tweak".into())));
        assert!(kinds.contains(&("com.example.program".into(), "program".into())));
        assert!(kinds.contains(&("com.example.driver".into(), "driver".into())));

        // Standalone program: install -> enabled, launch -> running, stop -> ready, uninstall.
        service.install_module("com.example.program").unwrap();
        let program = service.installed("com.example.program").unwrap().unwrap();
        assert_eq!(program.manifest.kind, "program");
        service.start_module("com.example.program").expect("program should start");
        assert_eq!(service.runner.runtime_info("com.example.program").process, "running");
        let state = service.bootstrap().unwrap();
        assert_eq!(state.modules.iter().find(|m| m.id == "com.example.program").unwrap().status, "running");
        service.stop_module("com.example.program").unwrap();
        assert_eq!(service.runner.runtime_info("com.example.program").process, "stopped");
        assert!(service.bootstrap().unwrap().modules.iter().find(|m| m.id == "com.example.program").unwrap().status == "installed");

        // Tweak: installing must not apply anything; apply/revert hooks run only on explicit action.
        service.install_module("com.example.tweak").unwrap();
        let tweak_data = paths.module_data_dir_for("com.example.tweak");
        assert!(paths.module_dir("com.example.tweak").exists());
        assert!(!tweak_data.join("state.json").exists(), "installing a tweak must not apply it");
        assert!(!service.config_snapshot().enabled["com.example.tweak"]);
        let message = service.set_module_enabled("com.example.tweak", true).unwrap();
        assert!(message.contains("Твик применён"), "{message}");
        assert!(fs::read_to_string(tweak_data.join("state.json")).unwrap().contains("\"version\":\"1.0.0\""));
        let state = service.bootstrap().unwrap();
        assert!(state.modules.iter().find(|m| m.id == "com.example.tweak").unwrap().status == "applied");
        assert!(service.set_module_enabled("com.example.tweak", true).unwrap().contains("уже применён"));
        service.set_module_enabled("com.example.tweak", false).unwrap();
        assert!(fs::read_to_string(tweak_data.join("state.json")).unwrap().contains("revert"));

        // Driver: install files -> not registered; explicit enable runs install hook; disable runs uninstall hook.
        service.install_module("com.example.driver").unwrap();
        let driver_data = paths.module_data_dir_for("com.example.driver");
        assert!(!driver_data.join("driver.json").exists());
        assert!(service.config_snapshot().enabled["com.example.driver"] == false);
        assert!(service.set_module_enabled("com.example.driver", true).unwrap().contains("Драйвер установлен"));
        assert!(fs::read_to_string(driver_data.join("driver.json")).unwrap().contains("\"installed\":true"));
        assert!(service.bootstrap().unwrap().modules.iter().find(|m| m.id == "com.example.driver").unwrap().status == "applied");
        assert!(service.set_module_enabled("com.example.driver", false).unwrap().contains("Драйвер удалён"));
        assert!(fs::read_to_string(driver_data.join("driver.json")).unwrap().contains("\"installed\":false"));

        // Applied tweak update: revert old version, replace files, require re-apply.
        service.set_module_enabled("com.example.tweak", true).unwrap();
        let tweak_v2 = test_package("com.example.tweak", KIND_TWEAK, "1.1.1");
        publish_release(&server, "example/tweak", "com.example.tweak", "1.1.1", &tweak_v2, false);
        let summary = service.check_updates(false).unwrap();
        assert!(summary.contains("Доступно обновлений: 1"), "{summary}");
        let update_message = service.update_module_command("com.example.tweak").unwrap();
        assert!(update_message.contains("1.0.0") && update_message.contains("1.1.1"), "{update_message}");
        assert!(fs::read_to_string(tweak_data.join("state.json")).unwrap().contains("revert"), "old tweak must be reverted before update");
        let config = service.config_snapshot();
        assert_eq!(config.enabled["com.example.tweak"], false, "updated tweak must not be re-applied automatically");
        let state = service.bootstrap().unwrap();
        let remote = state.modules.iter().find(|m| m.id == "com.example.tweak").unwrap();
        assert!(remote.installed && remote.installed_version.as_deref() == Some("1.1.1") && remote.status == "installed");
        assert!(tweak_data.join("history.log").is_file(), "module data must survive an update");
        service.set_module_enabled("com.example.tweak", true).unwrap();
        assert!(fs::read_to_string(tweak_data.join("state.json")).unwrap().contains("1.1.1"));

        // Bad checksum must be rejected before touching the installed program.
        let program_bad = test_package("com.example.program", KIND_PROGRAM, "1.2.0");
        publish_release(&server, "example/program", "com.example.program", "1.2.0", &program_bad, true);
        let error = service.update_module_command("com.example.program").unwrap_err().to_string();
        assert!(error.contains("Контрольная сумма"), "{error}");
        assert_eq!(service.installed("com.example.program").unwrap().unwrap().manifest.version, "1.0.0");

        // Enabled tweak is never auto-updated; disabled tweak is updated automatically.
        let tweak_v3 = test_package("com.example.tweak", KIND_TWEAK, "1.2.0");
        publish_release(&server, "example/tweak", "com.example.tweak", "1.2.0", &tweak_v3, false);
        service.save_config(ConfigPatch { auto_update_modules: Some(true), ..ConfigPatch::default() }).unwrap();
        let summary = service.check_updates(false).unwrap();
        assert!(summary.contains("Доступно обновлений: 1"), "{summary}");
        assert_eq!(service.installed("com.example.tweak").unwrap().unwrap().manifest.version, "1.1.1");
        service.set_module_enabled("com.example.tweak", false).unwrap();
        let summary = service.check_updates(false).unwrap();
        assert!(summary.contains("Автоматически обновлено модулей: 1"), "{summary}");
        assert_eq!(service.installed("com.example.tweak").unwrap().unwrap().manifest.version, "1.2.0");
        assert_eq!(service.config_snapshot().enabled["com.example.tweak"], false);

        // Applying then uninstalling runs revert first; driver uninstall hook runs on explicit uninstall.
        service.set_module_enabled("com.example.tweak", true).unwrap();
        service.uninstall_module("com.example.tweak").unwrap();
        assert!(!paths.module_dir("com.example.tweak").exists());
        assert!(!paths.module_data_dir_for("com.example.tweak").exists());
        assert!(service.installed("com.example.tweak").unwrap().is_none());
        service.uninstall_module("com.example.program").unwrap();
        service.uninstall_module("com.example.driver").unwrap();
        assert!(fs::read_to_string(paths.module_log_file("com.example.driver")).unwrap().contains("uninstall"));

        // Hub self-update download with SHA-256 verification.
        let fake_exe = b"fake-update-binary-for-tests".to_vec();
        let fake_hash = crate::github::sha256_hex(&fake_exe);
        server.route("/downloads/DopeHub.exe", 200, "application/octet-stream", fake_exe.clone());
        server.route("/downloads/hub-SHA256SUMS.txt", 200, "text/plain", format!("{fake_hash} *DopeHub.exe\n").into_bytes());
        let hub_release = json!({
            "tag_name": "v9.9.9", "name": "DopeHub 9.9.9", "body": "Test hub update", "published_at": "2026-12-29T10:00:00Z",
            "assets": [
                { "name": "DopeHub.exe", "browser_download_url": server.url("/downloads/DopeHub.exe"), "size": fake_exe.len() },
                { "name": "SHA256SUMS.txt", "browser_download_url": server.url("/downloads/hub-SHA256SUMS.txt"), "size": 90 }
            ]
        });
        server.route("/repos/example/hub/releases/latest", 200, "application/json", serde_json::to_vec(&hub_release).unwrap());
        service.save_config(ConfigPatch { hub_repo: Some("example/hub".into()), auto_update_modules: Some(false), ..ConfigPatch::default() }).unwrap();
        assert!(service.check_updates(false).unwrap().contains("Доступно обновлений: 1"));
        assert_eq!(service.bootstrap().unwrap().hub_update.state, "available");
        assert!(service.install_hub_update().unwrap().contains("9.9.9"));
        assert_eq!(service.bootstrap().unwrap().hub_update.state, "ready");
        assert_eq!(fs::read(paths.updates_dir.join("DopeHub-update.exe")).unwrap(), fake_exe);
        assert!(!service.exit_requested.load(Ordering::SeqCst));

        service.shutdown();
        std::env::remove_var("DOPE_HUB_GITHUB_API");
        std::env::remove_var("DOPE_HUB_RAW_BASE");
    }

    /// Optional live check against the public repositories. Set DOPE_HUB_TEST_TOKEN
    /// to avoid anonymous GitHub API rate limits. It never applies tweaks or starts
    /// GUI programs: it only refreshes the catalog, checks updates and reinstalls
    /// packages from GitHub Releases.
    #[test]
    #[ignore = "live GitHub network test; optionally set DOPE_HUB_TEST_TOKEN"]
    fn live_public_github_external_modules_flow() {
        std::env::remove_var("DOPE_HUB_GITHUB_API");
        std::env::remove_var("DOPE_HUB_RAW_BASE");
        let sandbox = TempDir::new().unwrap();
        let paths = Arc::new(AppPaths::from_root(sandbox.path().join("hub-data")));
        let service = HubService::new(paths.clone(), EventSink::new(|_| {}), Instant::now()).unwrap();
        assert_eq!(service.config_snapshot().hub_repo, "zomb1ch/dopehub");
        assert_eq!(service.config_snapshot().catalog_repo, "zomb1ch/dopehub-catalog");
        if let Ok(token) = std::env::var("DOPE_HUB_TEST_TOKEN") {
            if !token.trim().is_empty() {
                service.save_config(ConfigPatch { github_token: Some(token), ..ConfigPatch::default() }).unwrap();
            }
        }
        let catalog_message = service.refresh_catalog().expect("public catalog should load from GitHub");
        assert!(
            catalog_message.contains("модулей в удалённом каталоге —"),
            "unexpected catalog message: {catalog_message}"
        );
        let state = service.bootstrap().unwrap();
        assert_eq!(state.catalog.source, "github");
        let clock = state.modules.iter().find(|m| m.id == "com.dopehub.clock").expect("clock in catalog");
        assert!(clock.kind == "program" && clock.repo == "zomb1ch/dopehub-clock");
        let tweak = state.modules.iter().find(|m| m.id == "com.dopehub.file-extensions").expect("tweak in catalog");
        assert!(tweak.kind == "tweak" && tweak.repo == "zomb1ch/dopehub-file-extensions");
        let mixer = state
            .modules
            .iter()
            .find(|m| m.id == "com.dopehub.eartrumpet")
            .expect("EarTrumpet+ in catalog");
        assert!(mixer.kind == "program" && mixer.repo == "zomb1ch/dopehub-eartrumpet" && !mixer.installed);

        let summary = service.check_updates(false).expect("public update check should succeed");
        assert!(summary.contains("Доступно обновлений: 0"), "unexpected update summary: {summary}");
        let state = service.bootstrap().unwrap();
        assert_eq!(state.hub_update.state, "up_to_date");
        assert_eq!(state.hub_update.latest_version.as_deref(), Some(HUB_VERSION));
        assert!(state.modules.iter().all(|m| !m.update_available && m.compatible));

        for id in ["com.dopehub.clock", "com.dopehub.file-extensions", "com.dopehub.eartrumpet"] {
            if service.installed(id).unwrap().is_some() {
                service.uninstall_module(id).unwrap();
            }
        }
        for id in ["com.dopehub.clock", "com.dopehub.file-extensions", "com.dopehub.eartrumpet"] {
            let message = service.install_module(id).expect("install from public GitHub Release");
            assert!(message.contains("установлен"), "{message}");
            let installed = service.installed(id).unwrap().expect("installed after download");
            assert_eq!(installed.manifest.version, "1.0.0");
        }
        let state = service.bootstrap().unwrap();
        let clock = state.modules.iter().find(|m| m.id == "com.dopehub.clock").unwrap();
        let tweak = state.modules.iter().find(|m| m.id == "com.dopehub.file-extensions").unwrap();
        let mixer = state.modules.iter().find(|m| m.id == "com.dopehub.eartrumpet").unwrap();
        assert!(clock.installed && clock.enabled && clock.status == "installed");
        assert!(tweak.installed && !tweak.enabled && tweak.status == "installed", "tweak must stay unapplied after install");
        assert!(mixer.installed && mixer.enabled && mixer.status == "installed");
        service.shutdown();
    }

    /// Manual/network check: makes the REST API answer with a rate-limit 403,
    /// then installs a real public module through the github.com HTML fallback.
    /// It never launches the module's program.
    #[test]
    #[ignore = "live GitHub network test; exercises the non-API release fallback"]
    fn live_install_from_repo_when_github_api_is_rate_limited() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind rate-limit stub");
        listener.set_nonblocking(true).expect("nonblocking listener");
        let addr = listener.local_addr().unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_thread = stop.clone();
        let stub = thread::spawn(move || {
            while !stop_thread.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let mut buffer = [0u8; 2048];
                        let _ = stream.read(&mut buffer);
                        let body = r#"{"message":"API rate limit exceeded for 127.0.0.1","documentation_url":"https://docs.github.com/rest/overview/resources-in-the-rest-api#rate-limiting"}"#;
                        let response = format!(
                            "HTTP/1.1 403 Forbidden\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                            body.len(),
                            body
                        );
                        let _ = stream.write_all(response.as_bytes());
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(20));
                    }
                    Err(_) => break,
                }
            }
        });
        std::env::set_var("DOPE_HUB_GITHUB_API", format!("http://127.0.0.1:{}", addr.port()));
        std::env::remove_var("DOPE_HUB_RAW_BASE");
        let sandbox = TempDir::new().unwrap();
        let paths = Arc::new(AppPaths::from_root(sandbox.path().join("hub-data")));
        let service = HubService::new(paths.clone(), EventSink::new(|_| {}), Instant::now()).unwrap();
        let message = service
            .install_from_repo_command("zomb1ch/dopehub-eartrumpet")
            .expect("install should fall back to HTML release metadata when the API is rate limited");
        assert!(message.contains("установлен"), "{message}");
        let installed = service.installed("com.dopehub.eartrumpet").unwrap().expect("installed from fallback");
        assert_eq!(installed.manifest.kind, "program");
        assert_eq!(installed.manifest.version, "1.0.0");
        service.shutdown();
        stop.store(true, Ordering::SeqCst);
        let _ = stub.join();
        std::env::remove_var("DOPE_HUB_GITHUB_API");
    }
}
