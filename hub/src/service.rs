use std::collections::{BTreeMap, HashMap};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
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
use serde_json::{json, Map, Value};

use crate::catalog::{builtin_catalog, bundled_bytes};
use crate::events::{EventSink, RpcOutcome};
use crate::github::{
    checksum_for, fetch_expected_checksum, find_checksum_asset, pick_hub_asset, pick_module_asset, release_version,
    validate_catalog_file, verify_checksum, GitHub, MAX_HUB_BYTES, MAX_PACKAGE_BYTES, MAX_TEXT_ASSET_BYTES,
};
use crate::models::{
    build_action_inputs, is_compatible, normalize_repo, normalize_settings, validate_and_normalize_field,
    validate_branch, validate_module_id, ActionResponse, AppInfo, BootstrapState, CatalogCache, CatalogEntry, CatalogFile,
    CatalogView, Config, ConfigPatch, FieldDef, HubUpdateView, ModuleView, ReleaseInfo,
    DEFAULT_TIMEOUT_MS, HUB_SCHEMA_VERSION,
};
use crate::package::{append_hub_log, prepare_package, recover_stale_installations, scan_installed, write_temp_file};
use crate::paths::{unix_millis_now, AppPaths};
use crate::runtime::RuntimeManager;

pub const HUB_VERSION: &str = env!("CARGO_PKG_VERSION");
const GUIDE_TEXT: &str = include_str!("../../docs/MODULE_GUIDE.md");
const MAX_PANEL_BYTES: usize = 512 * 1024;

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

pub struct HubService {
    paths: Arc<AppPaths>,
    events: EventSink,
    config: Mutex<Config>,
    catalog_cache: Mutex<Vec<CatalogEntry>>,
    catalog_status: Mutex<CatalogStatus>,
    available_updates: Mutex<HashMap<String, String>>,
    hub_update: Mutex<HubUpdateRuntime>,
    runtime: RuntimeManager,
    install_lock: Mutex<()>,
    check_lock: AtomicBool,
    exit_requested: AtomicBool,
    background_started: AtomicBool,
    started_at: Instant,
    startup_ms: AtomicU64,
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

impl HubService {
    pub fn new(paths: Arc<AppPaths>, events: EventSink, started_at: Instant) -> Result<Arc<Self>> {
        paths.ensure()?;
        let config = load_config(&paths);
        let (catalog_cache, catalog_status) = load_catalog_cache(&paths);
        let hub_update = initial_hub_update(&config);
        let service = Arc::new(Self {
            paths: paths.clone(),
            events: events.clone(),
            config: Mutex::new(config.clone()),
            catalog_cache: Mutex::new(catalog_cache),
            catalog_status: Mutex::new(catalog_status),
            available_updates: Mutex::new(HashMap::new()),
            hub_update: Mutex::new(hub_update),
            runtime: RuntimeManager::new(events.clone()),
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
        // Keep the persisted config in sync with newly introduced defaults.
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
        let config = self.config.lock().clone();
        if config.seeded_demos {
            return Ok(());
        }
        for (entry, bytes) in crate::catalog::bundled_entries() {
            if self.installed(&entry.id)?.is_some() {
                continue;
            }
            match self.install_bytes_internal(bytes, Some(&entry.id), None, None, Some(true), true) {
                Ok(_) => {}
                Err(error) => append_hub_log(&self.paths, &format!("Не удалось установить встроенный модуль {}: {error:#}", entry.id)),
            }
        }
        {
            let mut guard = self.config.lock();
            guard.seeded_demos = true;
            self.persist_config(&guard)?;
        }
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
            loop {
                let Some(service) = weak.upgrade() else { break };
                let config = service.config_snapshot();
                let interval = Duration::from_secs(config.check_interval_hours.clamp(1, 168) * 3600);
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
                let idle_minutes = service.config_snapshot().runtime_idle_minutes;
                let reaped = service.runtime.reap_idle(Duration::from_secs(idle_minutes.saturating_mul(60)));
                if reaped > 0 {
                    append_hub_log(&service.paths, &format!("Остановлено по простою модулей: {reaped}"));
                }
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
            "saveModuleSetting" => {
                let id = arg_str(args, "id")?;
                let key = arg_str(args, "key")?;
                let value = args.get("value").cloned().unwrap_or(Value::Null);
                Ok(Value::String(self.save_module_setting(&id, &key, value)?))
            }
            "resetModuleSettings" => {
                let id = arg_str(args, "id")?;
                Ok(Value::String(self.reset_module_settings(&id)?))
            }
            "modulePanel" => {
                let id = arg_str(args, "id")?;
                self.module_panel(&id)
            }
            "runModuleAction" => {
                let id = arg_str(args, "id")?;
                let action_id = arg_str(args, "actionId")?;
                let inputs = args.get("inputs").cloned().unwrap_or(Value::Null);
                Ok(serde_json::to_value(self.run_module_action(&id, &action_id, inputs)?)?)
            }
            "stopModule" => {
                let id = arg_str(args, "id")?;
                Ok(Value::String(self.stop_module(&id)?))
            }
            "startModule" => {
                let id = arg_str(args, "id")?;
                Ok(Value::String(self.start_module(&id)?))
            }
            "checkUpdates" => Ok(Value::String(self.check_updates(false)?)),
            "installHubUpdate" => Ok(Value::String(self.install_hub_update()?)),
            "applyHubUpdate" => Ok(Value::String(self.apply_hub_update()?)),
            "openExternal" => {
                let url = arg_str(args, "url")?;
                self.open_external(&url)?;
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
            let name = manifest.map(|m| m.name.clone()).filter(|v| !v.is_empty()).unwrap_or_else(|| entry.name.clone());

            let installed_version = manifest.map(|m| m.version.clone());
            let repo = resolve_repo(&config, manifest, Some(entry)).unwrap_or_default();
            let installed_here = installed_module.is_some();
            let bundled_available = bundled_bytes(&entry.id).is_some();
            let enabled = installed_here && *config.enabled.get(&entry.id).unwrap_or(&true);
            let compatible = manifest.map(|m| is_compatible(m, HUB_VERSION)).unwrap_or(true);
            let runtime_info = self.runtime.info(&entry.id);
            let status = if !installed_here {
                "notInstalled"
            } else if !compatible {
                "incompatible"
            } else if !enabled {
                "disabled"
            } else {
                match runtime_info.process.as_str() {
                    "running" => "running",
                    "error" => "error",
                    _ => "idle",
                }
            };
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
            let settings_schema: Vec<FieldDef> = manifest.map(|m| m.settings.clone()).unwrap_or_default();
            let actions = manifest.map(|m| m.actions.clone()).unwrap_or_default();
            let settings = manifest
                .map(|m| normalize_settings(m, config.module_settings.get(&entry.id)))
                .unwrap_or_default();
            let permissions = manifest.map(|m| m.permissions.clone()).unwrap_or_default();
            let timeout_ms = manifest.map(|m| m.timeout()).unwrap_or(DEFAULT_TIMEOUT_MS);
            let homepage = manifest
                .map(|m| m.homepage.clone())
                .filter(|v| !v.is_empty())
                .unwrap_or_else(|| entry.homepage.clone());
            let summary = manifest
                .map(|m| m.summary.clone())
                .filter(|v| !v.is_empty())
                .unwrap_or_else(|| entry.summary.clone());
            let description = manifest
                .map(|m| m.description.clone())
                .filter(|v| !v.is_empty())
                .unwrap_or_else(|| entry.description.clone());
            let author = manifest
                .map(|m| m.author.clone())
                .filter(|v| !v.is_empty())
                .unwrap_or_else(|| entry.author.clone());
            let category = manifest
                .map(|m| m.category.clone())
                .filter(|v| !v.is_empty())
                .unwrap_or_else(|| entry.category.clone());
            let icon = manifest
                .map(|m| m.icon.clone())
                .filter(|v| !v.is_empty())
                .unwrap_or_else(|| entry.icon.clone());
            let accent = manifest
                .map(|m| m.accent.clone())
                .filter(|v| !v.is_empty())
                .unwrap_or_else(|| entry.accent.clone());

            modules.push(ModuleView {
                id: entry.id.clone(),
                name,
                installed_version,
                latest_version,
                summary,
                description,
                author,
                category,
                icon,
                accent,
                repo,
                homepage,
                installed: installed_here,
                bundled_available,
                enabled,
                compatible,
                update_available,
                status: status.to_string(),
                runtime: runtime_info,
                settings_schema,
                actions,
                settings,
                permissions,
                timeout_ms,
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
        if let Some(value) = patch.runtime_idle_minutes {
            if value > 1_440 {
                bail!("Тайм-аут простоя должен быть не больше 1440 минут");
            }
            next.runtime_idle_minutes = value;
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
    // Module installation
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
        if let Ok(repo) = normalize_repo(&entry.repo) {
            if !entry.repo.trim().is_empty() {
                let manifest = self.install_release_internal(&repo, Some(id), None, None)?;
                return Ok(format!("Модуль «{}» установлен", manifest.name));
            }
        }
        if let Some(bytes) = bundled_bytes(id) {
            let manifest = self.install_bytes_internal(bytes, Some(id), None, None, None, false)?;
            return Ok(format!("Модуль «{}» установлен из встроенного пакета", manifest.name));
        }
        bail!("У модуля «{id}» не указан GitHub-репозиторий. Установите его по ссылке owner/repo.")
    }

    fn install_from_repo_command(&self, repo_input: &str) -> Result<String> {
        let repo = normalize_repo(repo_input)?;
        let manifest = self.install_release_internal(&repo, None, None, None)?;
        let _ = repo;
        Ok(format!("Модуль «{}» версии {} установлен из GitHub", manifest.name, manifest.version))
    }

    fn release_package(
        &self,
        github: &GitHub,
        release: &ReleaseInfo,
        expected_id: Option<&str>,
        expected_version: &Version,
    ) -> Result<Vec<u8>> {
        let asset = pick_module_asset(release, expected_id.unwrap_or(""))?;
        let expected = fetch_expected_checksum(github, release, &asset.name)?;
        let bytes = github
            .download_asset(&asset.browser_download_url, MAX_PACKAGE_BYTES)
            .with_context(|| format!("Не удалось скачать пакет {}", asset.name))?;
        verify_checksum(&bytes, &expected, &asset.name)?;
        let _ = expected_version;
        Ok(bytes)
    }

    /// Downloads and installs the latest release of a module repository.
    /// When `current` is set and the latest release is not newer, returns UpToDate.
    fn install_release_internal(
        &self,
        repo: &str,
        expected_id: Option<&str>,
        current: Option<&Version>,
        preloaded_release: Option<&ReleaseInfo>,
    ) -> Result<crate::models::Manifest> {
        let config = self.config_snapshot();
        let github = GitHub::new(Some(&config.github_token));
        let release = match preloaded_release {
            Some(release) => release.clone(),
            None => github.latest_release(repo)?,
        };
        let version = release_version(&release)?;
        if let Some(current) = current {
            if version <= *current {
                bail!("__UP_TO_DATE__");
            }
        }
        let bytes = self.release_package(&github, &release, expected_id, &version)?;
        let manifest = self.install_bytes_internal(&bytes, expected_id, Some(&version), Some(repo), None, false)?;
        Ok(manifest)
    }

    fn update_from_release_internal(
        &self,
        repo: &str,
        installed: &crate::package::InstalledModule,
        release: &ReleaseInfo,
        version: &Version,
    ) -> Result<crate::models::Manifest> {
        let config = self.config_snapshot();
        let github = GitHub::new(Some(&config.github_token));
        let bytes = self.release_package(&github, release, Some(&installed.manifest.id), version)?;
        self.install_bytes_internal(&bytes, Some(&installed.manifest.id), Some(version), Some(repo), None, false)
    }

    fn install_bytes_internal(
        &self,
        bytes: &[u8],
        expected_id: Option<&str>,
        expected_version: Option<&Version>,
        repo_override: Option<&str>,
        force_enabled: Option<bool>,
        silent: bool,
    ) -> Result<crate::models::Manifest> {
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

        let target = self.paths.module_dir(&manifest.id);
        let backup = self.paths.modules_dir.join(format!("{}.backup", manifest.id));
        if backup.exists() {
            let _ = fs::remove_dir_all(&backup);
        }
        self.runtime.stop(&manifest.id);
        if target.exists() {
            if let Err(error) = fs::rename(&target, &backup) {
                prepared.discard();
                return Err(error).with_context(|| format!("Не удалось заменить установленный модуль {}", manifest.id));
            }
        }
        if let Err(error) = fs::rename(&prepared.staging_dir, &target) {
            if backup.exists() && !target.exists() {
                let _ = fs::rename(&backup, &target);
            }
            prepared.discard();
            return Err(error).with_context(|| format!("Не удалось установить модуль {}", manifest.id));
        }
        let _ = fs::remove_dir_all(&backup);
        fs::create_dir_all(self.paths.module_data_dir_for(&manifest.id))?;

        {
            let mut config = self.config.lock();
            if let Some(repo) = repo_override {
                let normalized = normalize_repo(repo)?;
                config.repo_overrides.insert(manifest.id.clone(), normalized);
            }
            let was_enabled = config.enabled.get(&manifest.id).copied();
            let enabled = force_enabled.unwrap_or_else(|| was_enabled.unwrap_or(true));
            config.enabled.insert(manifest.id.clone(), enabled);
            let normalized = normalize_settings(&manifest, config.module_settings.get(&manifest.id));
            config.module_settings.insert(manifest.id.clone(), normalized);
            self.persist_config(&config)?;
        }
        self.available_updates.lock().remove(&manifest.id);
        if !silent {
            self.events.refresh();
        }
        Ok(manifest)
    }

    fn uninstall_module(&self, id: &str) -> Result<String> {
        ensure_valid_id(id)?;
        let _install_guard = self.install_lock.lock();
        let installed = self
            .installed(id)?
            .ok_or_else(|| anyhow!("Модуль не установлен"))?;
        self.runtime.stop(id);
        let target = self.paths.module_dir(id);
        if target.exists() {
            fs::remove_dir_all(&target).with_context(|| format!("Не удалось удалить файлы модуля {}", installed.manifest.name))?;
        }
        let _ = fs::remove_dir_all(self.paths.module_data_dir_for(id));
        {
            let mut config = self.config.lock();
            config.enabled.remove(id);
            config.module_settings.remove(id);
            config.repo_overrides.remove(id);
            self.persist_config(&config)?;
        }
        self.available_updates.lock().remove(id);
        self.events.refresh();
        Ok(format!("Модуль «{}» удалён", installed.manifest.name))
    }

    fn set_module_enabled(&self, id: &str, enabled: bool) -> Result<String> {
        let installed = self.require_installed(id)?;
        if enabled && !is_compatible(&installed.manifest, HUB_VERSION) {
            bail!(
                "Модуль требует DopeHub {} или новее. Текущая версия — {HUB_VERSION}.",
                installed.manifest.min_hub_version.as_deref().unwrap_or("?")
            );
        }
        if !enabled {
            self.runtime.stop(id);
        }
        {
            let mut config = self.config.lock();
            config.enabled.insert(id.to_string(), enabled);
            self.persist_config(&config)?;
        }
        self.events.refresh();
        Ok(if enabled {
            format!("Модуль «{}» включён", installed.manifest.name)
        } else {
            format!("Модуль «{}» отключён", installed.manifest.name)
        })
    }

    fn module_setup(&self, id: &str) -> Result<(Config, crate::package::InstalledModule, Value)> {
        ensure_valid_id(id)?;
        let config = self.config_snapshot();
        let installed = self
            .installed(id)?
            .ok_or_else(|| anyhow!("Модуль не установлен"))?;
        if !is_compatible(&installed.manifest, HUB_VERSION) {
            bail!(
                "Модуль требует DopeHub {} или новее. Текущая версия — {HUB_VERSION}. Обновите хаб.",
                installed.manifest.min_hub_version.as_deref().unwrap_or("?")
            );
        }
        let settings = serde_json::to_value(normalize_settings(&installed.manifest, config.module_settings.get(id)))?;
        Ok((config, installed, settings))
    }

    fn ensure_enabled(&self, id: &str, config: &Config) -> Result<()> {
        if !config.enabled.get(id).copied().unwrap_or(true) {
            bail!("Модуль отключён. Включите его, чтобы продолжить.");
        }
        Ok(())
    }

    fn module_panel(&self, id: &str) -> Result<Value> {
        let (config, installed, settings) = self.module_setup(id)?;
        self.ensure_enabled(id, &config)?;
        let value = self.runtime.call(
            &installed.manifest,
            &installed.dir,
            &settings,
            &self.paths.module_data_dir_for(id),
            &self.paths.module_log_file(id),
            "getPanel",
            json!({}),
            Duration::from_millis(installed.manifest.timeout()),
        )?;
        normalize_panel(value)
    }

    fn run_module_action(&self, id: &str, action_id: &str, inputs: Value) -> Result<ActionResponse> {
        let (config, installed, settings) = self.module_setup(id)?;
        self.ensure_enabled(id, &config)?;
        let action = installed
            .manifest
            .actions
            .iter()
            .find(|action| action.id == action_id)
            .ok_or_else(|| anyhow!("У модуля нет действия «{action_id}»"))?
            .clone();
        let provided: Map<String, Value> = match inputs {
            Value::Object(map) => map,
            Value::Null => Map::new(),
            _ => bail!("Некорректные параметры действия"),
        };
        let inputs = build_action_inputs(&action, &provided)?;
        let timeout = Duration::from_millis(installed.manifest.timeout());
        let outcome = self.runtime.call(
            &installed.manifest,
            &installed.dir,
            &settings,
            &self.paths.module_data_dir_for(id),
            &self.paths.module_log_file(id),
            "runAction",
            json!({ "action": action.id, "inputs": Value::Object(inputs) }),
            timeout,
        )?;
        if outcome.to_string().len() > MAX_PANEL_BYTES {
            bail!("Модуль вернул слишком большой ответ");
        }
        let message = match &outcome {
            Value::String(text) => Some(truncate(text, 500)),
            Value::Object(map) => map
                .get("message")
                .and_then(Value::as_str)
                .map(|text| truncate(text, 500)),
            _ => None,
        };
        let (panel, panel_error) = match self.runtime.call(
            &installed.manifest,
            &installed.dir,
            &settings,
            &self.paths.module_data_dir_for(id),
            &self.paths.module_log_file(id),
            "getPanel",
            json!({}),
            timeout,
        ) {
            Ok(value) => match normalize_panel(value) {
                Ok(panel) => (Some(panel), None),
                Err(error) => (None, Some(format!("{error:#}"))),
            },
            Err(error) => (None, Some(format!("{error:#}"))),
        };
        self.events.refresh();
        Ok(ActionResponse {
            message: Some(message.unwrap_or_else(|| format!("Действие «{}» выполнено", action.label))),
            panel,
            panel_error,
        })
    }

    fn save_module_setting(&self, id: &str, key: &str, value: Value) -> Result<String> {
        let installed = self.require_installed(id)?;
        let field = installed
            .manifest
            .settings
            .iter()
            .find(|f| f.key == key)
            .ok_or_else(|| anyhow!("У модуля нет настройки «{key}»"))?;
        let normalized = validate_and_normalize_field(field, &value).map_err(|e| anyhow!(e))?;
        let settings_value = {
            let mut config = self.config.lock();
            config.module_settings.entry(id.to_string()).or_default().insert(key.to_string(), normalized);
            let normalized_all = normalize_settings(&installed.manifest, config.module_settings.get(id));
            self.persist_config(&config)?;
            serde_json::to_value(normalized_all)?
        };
        self.runtime.notify_settings(id, &settings_value);
        self.events.refresh();
        Ok("Сохранено".into())
    }

    fn reset_module_settings(&self, id: &str) -> Result<String> {
        let installed = self.require_installed(id)?;
        let settings_value = {
            let mut config = self.config.lock();
            config.module_settings.remove(id);
            let defaults = normalize_settings(&installed.manifest, None);
            let value = serde_json::to_value(&defaults)?;
            config.module_settings.insert(id.to_string(), defaults);
            self.persist_config(&config)?;
            value
        };
        self.runtime.notify_settings(id, &settings_value);
        self.events.refresh();
        Ok("Настройки сброшены к значениям по умолчанию".into())
    }

    fn stop_module(&self, id: &str) -> Result<String> {
        let installed = self.require_installed(id)?;
        let stopped = self.runtime.stop(id);
        self.events.refresh();
        Ok(if stopped {
            format!("Модуль «{}» остановлен", installed.manifest.name)
        } else {
            format!("Модуль «{}» уже остановлен", installed.manifest.name)
        })
    }

    fn start_module(&self, id: &str) -> Result<String> {
        let (config, installed, settings) = self.module_setup(id)?;
        self.ensure_enabled(id, &config)?;
        self.runtime.start(
            &installed.manifest,
            &installed.dir,
            settings,
            &self.paths.module_data_dir_for(id),
            &self.paths.module_log_file(id),
        )?;
        self.events.refresh();
        Ok(format!("Модуль «{}» запущен", installed.manifest.name))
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
        let manifest = self.update_from_release_internal(&repo, &installed, &release, &version)?;
        Ok(format!("Модуль «{}» обновлён: {before} → {}", manifest.name, manifest.version))
    }

    fn update_all_modules(&self) -> Result<String> {
        let ids: Vec<String> = self.available_updates.lock().keys().cloned().collect();
        if ids.is_empty() {
            return Ok("Доступных обновлений модулей нет. Сначала проверьте обновления.".into());
        }
        let mut updated = 0usize;
        let mut errors = Vec::new();
        for id in ids {
            match self.installed(&id) {
                Ok(Some(installed)) => {
                    let Some(repo) = self.resolve_repo(&id) else {
                        errors.push(format!("{}: не указан репозиторий", installed.manifest.name));
                        continue;
                    };
                    let current = match installed.manifest.version_parsed() {
                        Ok(version) => version,
                        Err(error) => {
                            errors.push(format!("{}: {error}", installed.manifest.name));
                            continue;
                        }
                    };
                    let config = self.config_snapshot();
                    let github = GitHub::new(Some(&config.github_token));
                    match github.latest_release(&repo).and_then(|release| {
                        let version = release_version(&release)?;
                        if version <= current {
                            self.available_updates.lock().remove(&id);
                            return Ok(None);
                        }
                        self.update_from_release_internal(&repo, &installed, &release, &version).map(Some)
                    }) {
                        Ok(Some(_)) => updated += 1,
                        Ok(None) => {}
                        Err(error) => errors.push(format!("{}: {error:#}", installed.manifest.name)),
                    }
                }
                Ok(None) => {
                    self.available_updates.lock().remove(&id);
                }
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

        // ---- Hub ----------------------------------------------------------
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
                    {
                        let mut guard = self.hub_update.lock();
                        let existing_ready = guard.state == "ready" && guard.ready_path.as_ref().is_some_and(|p| p.exists());
                        if !existing_ready {
                            *guard = runtime;
                        }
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

        // ---- Modules ------------------------------------------------------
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
                if config.auto_update_modules {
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

        // ---- Persist timestamp -------------------------------------------
        {
            let mut guard = self.config.lock();
            guard.last_update_check = Some(now);
            self.persist_config(&guard)?;
        }

        // ---- Automatic hub update ----------------------------------------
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
            let expected = checksum_for(&checksum_text, &asset_name)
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
            self.events.refresh();
        } else {
            self.events.refresh();
        }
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
        {
            let mut guard = self.hub_update.lock();
            guard.error = None;
        }
        Ok("Перезапуск DopeHub для применения обновления…".into())
    }

    // -----------------------------------------------------------------------
    // Misc helpers exposed to UI
    // -----------------------------------------------------------------------

    fn open_external(&self, url: &str) -> Result<()> {
        let url = url.trim();
        if url.len() > 2_000 || !(url.starts_with("https://") || url.starts_with("http://")) || url.chars().any(|c| c.is_whitespace() || c.is_control()) {
            bail!("Недопустимая ссылка");
        }
        open::that(url).context("Не удалось открыть ссылку в браузере")?;
        Ok(())
    }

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
        self.runtime.stop_all();
    }
}

// ---------------------------------------------------------------------------
// Free helpers
// ---------------------------------------------------------------------------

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

fn resolve_repo(config: &Config, manifest: Option<&crate::models::Manifest>, catalog: Option<&CatalogEntry>) -> Option<String> {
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

fn normalize_panel(value: Value) -> Result<Value> {
    let Value::Object(ref map) = value else {
        bail!("Модуль вернул некорректную панель: ожидается объект с полем blocks");
    };
    let Some(Value::Array(blocks)) = map.get("blocks") else {
        bail!("Модуль вернул некорректную панель: ожидается массив blocks");
    };
    if blocks.len() > 24 {
        bail!("Модуль вернул слишком много блоков панели (лимит 24)");
    }
    if serde_json::to_string(&value)?.len() > MAX_PANEL_BYTES {
        bail!("Панель модуля слишком большая (лимит 512 КБ)");
    }
    Ok(value)
}

fn open_folder(path: &Path, what: &str) -> Result<()> {
    fs::create_dir_all(path)?;
    open::that(path).with_context(|| format!("Не удалось открыть {what}"))?;
    Ok(())
}

fn open_path(path: &Path, what: &str) -> Result<()> {
    open::that(path).with_context(|| format!("Не удалось открыть {what}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::github::sha256_hex;
    use std::collections::HashMap;
    use std::io::{Cursor, Read, Write};
    use std::net::TcpListener;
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
                        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(8));
                        }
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
        let response = routes.lock().get(&path).cloned().unwrap_or_else(|| (404, "text/plain".into(), b"not found".to_vec()));
        let (status, content_type, body) = response;
        let reason = match status {
            200 => "OK",
            404 => "Not Found",
            _ => "Error",
        };
        let header = format!(
            "HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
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
                let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
                writer.start_file(*name, options).unwrap();
                writer.write_all(data).unwrap();
            }
            writer.finish().unwrap();
        }
        cursor.into_inner()
    }

    fn remote_module_package(version: &str) -> Vec<u8> {
        let manifest = json!({
            "schemaVersion": 1,
            "id": "com.example.remote",
            "name": "Remote Test Module",
            "version": version,
            "summary": "Mock GitHub module",
            "runtime": { "command": "node", "args": ["backend/index.cjs"] },
            "timeoutMs": 6000,
            "settings": [
                { "key": "greeting", "type": "text", "label": "Приветствие", "default": "Привет" }
            ],
            "actions": [
                { "id": "echo", "label": "Эхо", "inputs": [{ "key": "text", "type": "text", "label": "Текст" }] }
            ]
        });
        let backend = format!(
            r#"
const readline = require('node:readline');
const VERSION = '{version}';
let settings = {{}};
function send(message) {{ process.stdout.write(JSON.stringify(message) + '\n'); }}
function panel() {{
  return {{ blocks: [
    {{ type: 'stats', items: [{{ label: 'greeting', value: String(settings.greeting) + ':' + VERSION }}] }},
    {{ type: 'callout', tone: 'info', title: 'version', text: VERSION }}
  ] }};
}}
const rl = readline.createInterface({{ input: process.stdin, crlfDelay: Infinity }});
process.stdin.on('end', () => process.exit(0));
rl.on('line', (line) => {{
  const message = JSON.parse(line);
  if (message.id === undefined) {{
    if (message.method === 'settingsChanged') settings = message.params.settings;
    return;
  }}
  try {{
    let result = null;
    if (message.method === 'initialize') {{ settings = message.params.settings; require('node:fs').mkdirSync(message.params.module.dataDir, {{ recursive: true }}); result = {{ ready: true }}; }}
    else if (message.method === 'ping') result = {{ pong: true }};
    else if (message.method === 'call' && message.params.method === 'getPanel') result = panel();
    else if (message.method === 'call' && message.params.method === 'runAction') result = {{ message: 'echo:' + String(message.params.params.inputs.text) }};
    else if (message.method === 'shutdown') {{ send({{ jsonrpc: '2.0', id: message.id, result: {{ ok: true }} }}); setTimeout(() => process.exit(0), 10); return; }}
    else throw new Error('unknown method');
    send({{ jsonrpc: '2.0', id: message.id, result }});
  }} catch (error) {{
    send({{ jsonrpc: '2.0', id: message.id, error: {{ code: -32601, message: error.message }} }});
  }}
}});
"#,
            version = version
        );
        zip_package(&[("module.json", manifest.to_string().as_bytes()), ("backend/index.cjs", backend.as_bytes())])
    }

    fn publish_module_release(server: &MockServer, repo: &str, version: &str, package: &[u8], bad_checksum: bool) {
        let asset_name = format!("com.example.remote-{version}.dhmod");
        let download_path = format!("/downloads/{asset_name}");
        let checksum = if bad_checksum { "0".repeat(64) } else { sha256_hex(package) };
        let checksum_text = format!("{checksum} *{asset_name}\n");
        server.route(&download_path, 200, "application/octet-stream", package.to_vec());
        server.route("/downloads/SHA256SUMS.txt", 200, "text/plain", checksum_text.into_bytes());
        let release = json!({
            "tag_name": format!("v{version}"),
            "name": format!("Release {version}"),
            "body": format!("Изменения версии {version}"),
            "published_at": "2026-12-28T10:00:00Z",
            "assets": [
                { "name": asset_name, "browser_download_url": server.url(&download_path), "size": package.len() },
                { "name": "SHA256SUMS.txt", "browser_download_url": server.url("/downloads/SHA256SUMS.txt"), "size": 80 }
            ]
        });
        server.route(&format!("/repos/{repo}/releases/latest"), 200, "application/json", serde_json::to_vec(&release).unwrap());
    }

    #[test]
    fn end_to_end_install_update_settings_and_hub_download() {
        let sandbox = TempDir::new().unwrap();
        let paths = Arc::new(AppPaths::from_root(sandbox.path().join("hub-data")));
        let server = MockServer::start();
        // These hooks are read by GitHub::new for every request. This is the only
        // test in the binary that talks to the mock network, so process-wide env
        // variables are safe here.
        std::env::set_var("DOPE_HUB_GITHUB_API", server.url(""));
        std::env::set_var("DOPE_HUB_RAW_BASE", server.url("/raw"));

        let events = EventSink::new(|_| {});
        let service = HubService::new(paths.clone(), events, Instant::now()).expect("service starts");
        service
            .save_config(ConfigPatch {
                hub_repo: Some(String::new()),
                catalog_repo: Some(String::new()),
                auto_update_modules: Some(false),
                ..ConfigPatch::default()
            })
            .unwrap();

        // First run installs both bundled demo modules without any network.
        let initial = service.bootstrap().unwrap();
        assert_eq!(initial.modules.len(), 2, "bundled demos must be present");
        assert!(initial.modules.iter().all(|m| m.installed && m.enabled));
        assert!(initial.modules.iter().any(|m| m.id == "com.dopehub.notes" && m.status == "idle"));
        let config = service.config_snapshot();
        assert!(config.seeded_demos);
        assert!(paths.module_dir("com.dopehub.notes").join("module.json").is_file());

        // Catalog + first module release.
        let catalog = json!({
            "schemaVersion": 1,
            "modules": [{
                "id": "com.example.remote",
                "name": "Remote Test Module",
                "version": "1.0.0",
                "summary": "Mock GitHub module",
                "description": "Устанавливается из локального mock-сервера GitHub API.",
                "author": "Tests",
                "category": "Тесты",
                "icon": "flask",
                "accent": "#A78BFA",
                "repo": "example/remote",
                "homepage": "https://example.test/remote"
            }]
        });
        server.route("/raw/example/catalog/main/catalog.json", 200, "application/json", serde_json::to_vec(&catalog).unwrap());
        let package_v1 = remote_module_package("1.0.0");
        publish_module_release(&server, "example/remote", "1.0.0", &package_v1, false);

        service
            .save_config(ConfigPatch {
                catalog_repo: Some("example/catalog".into()),
                catalog_branch: Some("main".into()),
                auto_update_modules: Some(false),
                ..ConfigPatch::default()
            })
            .unwrap();
        assert!(service.refresh_catalog().unwrap().contains("1"));
        let state = service.bootstrap().unwrap();
        assert_eq!(state.catalog.source, "github");
        let remote = state.modules.iter().find(|m| m.id == "com.example.remote").expect("catalog module visible");
        assert!(!remote.installed && remote.source == "github" && remote.repo == "example/remote");
        assert_eq!(remote.status, "notInstalled");

        service.install_module("com.example.remote").unwrap();
        let installed = service.installed("com.example.remote").unwrap().expect("remote installed");
        assert_eq!(installed.manifest.version, "1.0.0");
        assert!(paths.module_dir("com.example.remote").join("backend/index.cjs").is_file());
        assert!(service.config_snapshot().enabled["com.example.remote"]);

        // Settings are normalized and reach the backend; panel and action use real Node RPC.
        service.save_module_setting("com.example.remote", "greeting", json!("Привет из теста")).unwrap();
        assert!(service.save_module_setting("com.example.remote", "missing_key", json!("x")).is_err());
        let panel = service.module_panel("com.example.remote").unwrap();
        let panel_text = panel.to_string();
        assert!(panel_text.contains("Привет из теста:1.0.0"), "unexpected panel: {panel_text}");
        assert_eq!(service.runtime.info("com.example.remote").process, "running");
        let action = service.run_module_action("com.example.remote", "echo", json!({ "text": "раз" })).unwrap();
        assert!(action.message.unwrap_or_default().contains("echo:раз"));
        assert!(service.run_module_action("com.example.remote", "missing", json!({})).is_err());
        assert!(service.run_module_action("com.example.remote", "echo", json!({ "wrong": 1 })).is_ok());

        // Newer release is discovered; manual update keeps settings and restarts the backend.
        let package_v2 = remote_module_package("1.1.1");
        publish_module_release(&server, "example/remote", "1.1.1", &package_v2, false);
        let summary = service.check_updates(false).unwrap();
        assert!(summary.contains("Доступно обновлений: 1"), "unexpected summary: {summary}");
        let state = service.bootstrap().unwrap();
        let remote = state.modules.iter().find(|m| m.id == "com.example.remote").unwrap();
        assert!(remote.update_available && remote.latest_version.as_deref() == Some("1.1.1"));
        let update_message = service.update_module_command("com.example.remote").unwrap();
        assert!(update_message.contains("1.0.0") && update_message.contains("1.1.1"));
        let installed = service.installed("com.example.remote").unwrap().unwrap();
        assert_eq!(installed.manifest.version, "1.1.1");
        let config = service.config_snapshot();
        assert_eq!(config.module_settings["com.example.remote"]["greeting"], json!("Привет из теста"));
        assert!(service.available_updates.lock().get("com.example.remote").is_none());
        let panel_after_update = service.module_panel("com.example.remote").unwrap().to_string();
        assert!(panel_after_update.contains("Привет из теста:1.1.1"), "panel after update: {panel_after_update}");
        let no_update = service.update_module_command("com.example.remote").unwrap();
        assert!(no_update.contains("последняя версия"), "{no_update}");

        // A release with a bad checksum must be rejected without replacing the installed package.
        let package_bad = remote_module_package("1.2.0");
        publish_module_release(&server, "example/remote", "1.2.0", &package_bad, true);
        let bad_update = service.update_module_command("com.example.remote").unwrap_err().to_string();
        assert!(bad_update.contains("Контрольная сумма"), "unexpected error: {bad_update}");
        assert_eq!(service.installed("com.example.remote").unwrap().unwrap().manifest.version, "1.1.1");
        assert!(service.runtime.info("com.example.remote").process == "running");

        // Installing an existing module from an explicit repo link reuses the override.
        assert!(service.install_from_repo_command("https://github.com/example/remote.git").is_err(), "bad-checksum latest release should fail");

        // Remove a newer bad release and verify uninstall cleans files, data and persisted config.
        let good_v3_package = remote_module_package("1.2.0");
        publish_module_release(&server, "example/remote", "1.2.0", &good_v3_package, false);
        assert!(service.install_from_repo_command("example/remote").unwrap().contains("1.2.0"));
        assert!(paths.module_data_dir_for("com.example.remote").is_dir());
        let uninstall_message = service.uninstall_module("com.example.remote").unwrap();
        assert!(uninstall_message.contains("удалён"));
        assert!(!paths.module_dir("com.example.remote").exists());
        assert!(!paths.module_data_dir_for("com.example.remote").exists());
        let config = service.config_snapshot();
        assert!(config.enabled.get("com.example.remote").is_none());
        assert!(config.module_settings.get("com.example.remote").is_none());
        let state = service.bootstrap().unwrap();
        let remote = state.modules.iter().find(|m| m.id == "com.example.remote").unwrap();
        assert!(!remote.installed);
        assert!(service.module_panel("com.example.remote").is_err());

        // Self-update download: latest release must contain DopeHub.exe + SHA256SUMS.txt.
        let fake_exe = b"fake-update-binary-for-tests".to_vec();
        let fake_hash = sha256_hex(&fake_exe);
        server.route("/downloads/DopeHub.exe", 200, "application/octet-stream", fake_exe.clone());
        server.route(
            "/downloads/hub-SHA256SUMS.txt",
            200,
            "text/plain",
            format!("{fake_hash} *DopeHub.exe\n").into_bytes(),
        );
        let hub_release = json!({
            "tag_name": "v9.9.9",
            "name": "DopeHub 9.9.9",
            "body": "Тестовое обновление хаба",
            "published_at": "2026-12-29T10:00:00Z",
            "assets": [
                { "name": "DopeHub.exe", "browser_download_url": server.url("/downloads/DopeHub.exe"), "size": fake_exe.len() },
                { "name": "SHA256SUMS.txt", "browser_download_url": server.url("/downloads/hub-SHA256SUMS.txt"), "size": 90 }
            ]
        });
        server.route("/repos/example/hub/releases/latest", 200, "application/json", serde_json::to_vec(&hub_release).unwrap());
        service.save_config(ConfigPatch { hub_repo: Some("example/hub".into()), ..ConfigPatch::default() }).unwrap();
        let summary = service.check_updates(false).unwrap();
        assert!(summary.contains("Доступно обновлений: 1"), "{summary}");
        let state = service.bootstrap().unwrap();
        assert_eq!(state.hub_update.state, "available");
        assert_eq!(state.hub_update.latest_version.as_deref(), Some("9.9.9"));
        let download_message = service.install_hub_update().unwrap();
        assert!(download_message.contains("9.9.9"));
        let state = service.bootstrap().unwrap();
        assert_eq!(state.hub_update.state, "ready");
        let downloaded = fs::read(paths.updates_dir.join("DopeHub-update.exe")).unwrap();
        assert_eq!(downloaded, fake_exe);
        assert!(!service.exit_requested.load(Ordering::SeqCst), "downloading alone must not request exit");

        // Automatic module update: a newly published release is installed during check_updates.
        let package_v4 = remote_module_package("1.3.0");
        publish_module_release(&server, "example/remote", "1.3.0", &package_v4, false);
        service.install_module("com.example.remote").unwrap();
        assert_eq!(service.installed("com.example.remote").unwrap().unwrap().manifest.version, "1.3.0");
        let package_v5 = remote_module_package("1.3.1");
        publish_module_release(&server, "example/remote", "1.3.1", &package_v5, false);
        service.save_config(ConfigPatch { auto_update_modules: Some(true), ..ConfigPatch::default() }).unwrap();
        let summary = service.check_updates(false).unwrap();
        assert!(summary.contains("Автоматически обновлено модулей: 1"), "unexpected auto-update summary: {summary}");
        assert_eq!(service.installed("com.example.remote").unwrap().unwrap().manifest.version, "1.3.1");
        let state = service.bootstrap().unwrap();
        let remote = state.modules.iter().find(|m| m.id == "com.example.remote").unwrap();
        assert!(remote.installed && !remote.update_available && remote.installed_version.as_deref() == Some("1.3.1"));
        assert!(service.available_updates.lock().get("com.example.remote").is_none());

        service.shutdown();
        std::env::remove_var("DOPE_HUB_GITHUB_API");
        std::env::remove_var("DOPE_HUB_RAW_BASE");
    }

    /// Optional live check against the real public repositories. It needs
    /// internet access; set DOPE_HUB_TEST_TOKEN to a GitHub token to avoid the
    /// unauthenticated API rate limit. Run with:
    /// `cargo test -p dopehub live_public_github -- --ignored --nocapture`
    #[test]
    #[ignore = "live GitHub network test; optionally set DOPE_HUB_TEST_TOKEN"]
    fn live_public_github_catalog_and_demo_modules_flow() {
        std::env::remove_var("DOPE_HUB_GITHUB_API");
        std::env::remove_var("DOPE_HUB_RAW_BASE");
        let sandbox = TempDir::new().unwrap();
        let paths = Arc::new(AppPaths::from_root(sandbox.path().join("hub-data")));
        let service = HubService::new(paths.clone(), EventSink::new(|_| {}), Instant::now()).unwrap();
        let config = service.config_snapshot();
        assert_eq!(config.hub_repo, "zomb1ch/dopehub");
        assert_eq!(config.catalog_repo, "zomb1ch/dopehub-catalog");
        if let Ok(token) = std::env::var("DOPE_HUB_TEST_TOKEN") {
            if !token.trim().is_empty() {
                service.save_config(ConfigPatch { github_token: Some(token), ..ConfigPatch::default() }).unwrap();
            }
        }

        let catalog_message = service.refresh_catalog().expect("public catalog should load from GitHub");
        assert!(catalog_message.contains("2"), "unexpected catalog message: {catalog_message}");
        let state = service.bootstrap().unwrap();
        assert_eq!(state.catalog.source, "github");
        for id in ["com.dopehub.notes", "com.dopehub.pulse"] {
            let module = state.modules.iter().find(|m| m.id == id).expect("demo module in public catalog");
            assert!(module.repo == format!("zomb1ch/dopehub-{}", id.rsplit('.').next().unwrap()));
        }

        let summary = service.check_updates(false).expect("public update check should succeed");
        assert!(summary.contains("Доступно обновлений: 0"), "unexpected update summary: {summary}");
        let state = service.bootstrap().unwrap();
        assert_eq!(state.hub_update.state, "up_to_date");
        assert_eq!(state.hub_update.latest_version.as_deref(), Some(HUB_VERSION));
        assert!(state.modules.iter().all(|m| !m.update_available && m.compatible));

        // Replace the bundled copies with packages installed from the real
        // GitHub Releases, then exercise their backends.
        for id in ["com.dopehub.notes", "com.dopehub.pulse"] {
            service.uninstall_module(id).unwrap();
        }
        for id in ["com.dopehub.notes", "com.dopehub.pulse"] {
            let message = service.install_module(id).expect("install from public GitHub Release");
            assert!(message.contains("установлен"), "{message}");
            let installed = service.installed(id).unwrap().expect("installed after download");
            assert_eq!(installed.manifest.version, "1.0.0");
            assert!(service.module_panel(id).is_ok(), "panel should load for {id}");
        }
        let action = service
            .run_module_action("com.dopehub.notes", "add_note", json!({ "text": "Живой тест GitHub" }))
            .expect("add_note on installed module");
        let panel = action.panel.expect("panel refreshed after action");
        assert!(panel.to_string().contains("Живой тест GitHub"));
        let pulse_panel = service.module_panel("com.dopehub.pulse").unwrap().to_string();
        assert!(pulse_panel.contains("Загрузка CPU") && pulse_panel.contains("Занято памяти"));
        service.shutdown();
    }
}
