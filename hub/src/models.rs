use std::collections::BTreeMap;

use anyhow::{bail, Context, Result};
use semver::Version;
use serde::{Deserialize, Serialize};

pub const HUB_SCHEMA_VERSION: u32 = 2;
pub const DEFAULT_HOOK_TIMEOUT_MS: u64 = 120_000;

fn default_schema() -> u32 {
    HUB_SCHEMA_VERSION
}

fn default_timeout() -> u64 {
    DEFAULT_HOOK_TIMEOUT_MS
}

fn default_true() -> bool {
    true
}

fn default_interval() -> u64 {
    6
}

fn default_branch() -> String {
    "main".to_string()
}

pub const KIND_PROGRAM: &str = "program";
pub const KIND_TWEAK: &str = "tweak";
pub const KIND_DRIVER: &str = "driver";

pub fn is_valid_kind(kind: &str) -> bool {
    matches!(kind, KIND_PROGRAM | KIND_TWEAK | KIND_DRIVER)
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CommandSpec {
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    /// "none" or "admin". Defaults: admin for driver hooks, none otherwise.
    #[serde(default)]
    pub elevation: Option<String>,
    /// Per-command timeout for lifecycle hooks (ms). Falls back to manifest timeoutMs.
    #[serde(default)]
    pub timeout_ms: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    #[serde(default = "default_schema")]
    pub schema_version: u32,
    pub id: String,
    pub name: String,
    pub version: String,
    /// "program" | "tweak" | "driver"
    pub kind: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub icon: String,
    #[serde(default)]
    pub accent: String,
    #[serde(default)]
    pub repo: String,
    #[serde(default)]
    pub homepage: String,
    #[serde(default)]
    pub license: String,
    #[serde(default)]
    pub min_hub_version: Option<String>,
    #[serde(default = "default_timeout")]
    pub timeout_ms: u64,
    #[serde(default)]
    pub permissions: Vec<String>,
    /// Standalone program. Required for kind=program.
    #[serde(default)]
    pub run: Option<CommandSpec>,
    /// Windows tweak: apply and revert are required for kind=tweak.
    #[serde(default)]
    pub apply: Option<CommandSpec>,
    #[serde(default)]
    pub revert: Option<CommandSpec>,
    /// Driver: install and uninstall are required for kind=driver.
    #[serde(default)]
    pub install: Option<CommandSpec>,
    #[serde(default)]
    pub uninstall: Option<CommandSpec>,
}

impl Manifest {
    pub fn timeout(&self) -> u64 {
        if self.timeout_ms == 0 {
            DEFAULT_HOOK_TIMEOUT_MS
        } else {
            self.timeout_ms
        }
    }

    pub fn version_parsed(&self) -> Result<Version> {
        Version::parse(&self.version).with_context(|| format!("Некорректная версия модуля «{}»", self.version))
    }

    pub fn effective_elevation(&self, spec: &CommandSpec) -> &str {
        match spec.elevation.as_deref() {
            Some("admin") => "admin",
            Some(_) => "none",
            None => {
                if self.kind == KIND_DRIVER {
                    "admin"
                } else {
                    "none"
                }
            }
        }
    }

    pub fn uses_elevation(&self) -> bool {
        let specs: Vec<&CommandSpec> = match self.kind.as_str() {
            KIND_PROGRAM => self.run.iter().collect(),
            KIND_TWEAK => self.apply.iter().chain(self.revert.iter()).collect(),
            KIND_DRIVER => self.install.iter().chain(self.uninstall.iter()).collect(),
            _ => Vec::new(),
        };
        specs.into_iter().any(|spec| self.effective_elevation(spec) == "admin")
    }

    pub fn spec_for(&self, action: LifecycleAction) -> Option<&CommandSpec> {
        match action {
            LifecycleAction::Run => self.run.as_ref(),
            LifecycleAction::Apply => self.apply.as_ref(),
            LifecycleAction::Revert => self.revert.as_ref(),
            LifecycleAction::Install => self.install.as_ref(),
            LifecycleAction::Uninstall => self.uninstall.as_ref(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LifecycleAction {
    Run,
    Apply,
    Revert,
    Install,
    Uninstall,
}

impl LifecycleAction {
    pub fn key(self) -> &'static str {
        match self {
            LifecycleAction::Run => "run",
            LifecycleAction::Apply => "apply",
            LifecycleAction::Revert => "revert",
            LifecycleAction::Install => "install",
            LifecycleAction::Uninstall => "uninstall",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Config {
    #[serde(default)]
    pub hub_repo: String,
    #[serde(default)]
    pub catalog_repo: String,
    #[serde(default = "default_branch")]
    pub catalog_branch: String,
    #[serde(default = "default_true")]
    pub auto_check_updates: bool,
    #[serde(default = "default_interval")]
    pub check_interval_hours: u64,
    #[serde(default)]
    pub auto_update_hub: bool,
    #[serde(default = "default_true")]
    pub auto_update_modules: bool,
    #[serde(default)]
    pub github_token: String,
    #[serde(default)]
    pub seeded_demos: bool,
    #[serde(default)]
    pub enabled: BTreeMap<String, bool>,
    #[serde(default)]
    pub repo_overrides: BTreeMap<String, String>,
    #[serde(default)]
    pub last_update_check: Option<String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            hub_repo: option_env!("DOPE_HUB_REPO").unwrap_or("zomb1ch/dopehub").to_string(),
            catalog_repo: option_env!("DOPE_CATALOG_REPO").unwrap_or("zomb1ch/dopehub-catalog").to_string(),
            catalog_branch: default_branch(),
            auto_check_updates: true,
            check_interval_hours: default_interval(),
            auto_update_hub: false,
            auto_update_modules: true,
            github_token: String::new(),
            seeded_demos: false,
            enabled: BTreeMap::new(),
            repo_overrides: BTreeMap::new(),
            last_update_check: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CatalogEntry {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub elevated: Option<bool>,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub icon: String,
    #[serde(default)]
    pub accent: String,
    #[serde(default)]
    pub repo: String,
    #[serde(default)]
    pub homepage: String,
}

impl CatalogEntry {
    pub fn kind_or_program(&self) -> &str {
        self.kind.as_deref().filter(|kind| is_valid_kind(kind)).unwrap_or(KIND_PROGRAM)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogFile {
    #[serde(default = "default_schema")]
    pub schema_version: u32,
    #[serde(default)]
    pub modules: Vec<CatalogEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogCache {
    pub fetched_at: String,
    #[serde(default)]
    pub modules: Vec<CatalogEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReleaseAsset {
    pub name: String,
    pub browser_download_url: String,
    #[serde(default)]
    pub size: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReleaseInfo {
    pub tag_name: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub body: Option<String>,
    #[serde(default)]
    pub published_at: Option<String>,
    #[serde(default)]
    pub html_url: Option<String>,
    #[serde(default)]
    pub assets: Vec<ReleaseAsset>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeView {
    /// running | stopped
    pub process: String,
    pub pid: Option<u32>,
    pub started_at: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModuleView {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub installed_version: Option<String>,
    pub latest_version: Option<String>,
    pub summary: String,
    pub description: String,
    pub author: String,
    pub category: String,
    pub icon: String,
    pub accent: String,
    pub repo: String,
    pub homepage: String,
    pub installed: bool,
    pub bundled_available: bool,
    pub enabled: bool,
    pub compatible: bool,
    pub update_available: bool,
    pub elevated: bool,
    /// notInstalled | disabled | installed | running | applied | error
    pub status: String,
    pub runtime: RuntimeView,
    pub last_error: Option<String>,
    pub permissions: Vec<String>,
    pub timeout_ms: u64,
    pub installed_at: Option<String>,
    /// github | bundled | local
    pub source: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HubUpdateView {
    pub configured: bool,
    pub current_version: String,
    pub latest_version: Option<String>,
    pub available: bool,
    pub notes: Option<String>,
    pub published_at: Option<String>,
    pub asset_name: Option<String>,
    pub size: Option<u64>,
    /// disabled | idle | up_to_date | available | downloading | ready | error
    pub state: String,
    pub error: Option<String>,
    pub checked_at: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogView {
    /// builtin | cache | github
    pub source: String,
    pub fetched_at: Option<String>,
    pub error: Option<String>,
    pub remote_count: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub name: String,
    pub version: String,
    pub data_dir: String,
    pub logs_dir: String,
    pub startup_ms: u64,
    pub platform: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BootstrapState {
    pub app: AppInfo,
    pub config: Config,
    pub github_token_set: bool,
    pub modules: Vec<ModuleView>,
    pub hub_update: HubUpdateView,
    pub catalog: CatalogView,
    pub update_checking: bool,
    pub last_update_check: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ConfigPatch {
    pub hub_repo: Option<String>,
    pub catalog_repo: Option<String>,
    pub catalog_branch: Option<String>,
    pub auto_check_updates: Option<bool>,
    pub check_interval_hours: Option<u64>,
    pub auto_update_hub: Option<bool>,
    pub auto_update_modules: Option<bool>,
    pub github_token: Option<String>,
}

// ---------------------------------------------------------------------------
// Validation
// ---------------------------------------------------------------------------

pub fn validate_module_id(id: &str) -> bool {
    if id.len() < 3 || id.len() > 80 || !id.contains('.') {
        return false;
    }
    let mut chars = id.chars();
    let Some(first) = chars.next() else { return false };
    if !first.is_ascii_lowercase() && !first.is_ascii_digit() {
        return false;
    }
    let last = id.chars().last().unwrap_or_default();
    if !last.is_ascii_alphanumeric() {
        return false;
    }
    id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' || c == '-' || c == '_')
        && !id.contains("..")
        && !id.contains("--")
}

fn valid_slug(value: &str, max_len: usize) -> bool {
    !value.is_empty()
        && value.len() <= max_len
        && value.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_' || c == '.')
}

pub fn is_hex_color(value: &str) -> bool {
    value.len() == 7
        && value.starts_with('#')
        && value.chars().skip(1).all(|c| c.is_ascii_hexdigit())
}

fn validate_command_spec(spec: &CommandSpec, manifest: &Manifest, label: &str) -> Result<()> {
    let ctx = format!("module.json ({}), {}", manifest.id, label);
    let command = spec.command.trim();
    if command.is_empty() || command.len() > 260 {
        bail!("{ctx}: command не задан или слишком длинный");
    }
    if command.chars().any(|c| c.is_control() || c == '\0' || c == '"') {
        bail!("{ctx}: command содержит недопустимые символы");
    }
    if spec.args.len() > 32 || spec.args.iter().any(|a| a.len() > 2048 || a.contains('\0')) {
        bail!("{ctx}: слишком много или слишком длинные args");
    }
    if spec.env.len() > 32 {
        bail!("{ctx}: слишком много переменных env");
    }
    for (key, value) in &spec.env {
        if key.is_empty() || key.len() > 80 || !key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            bail!("{ctx}: некорректное имя переменной окружения «{key}»");
        }
        if value.len() > 4096 || value.contains('\0') {
            bail!("{ctx}: слишком длинное значение переменной «{key}»");
        }
    }
    if let Some(elevation) = &spec.elevation {
        if !matches!(elevation.as_str(), "none" | "admin") {
            bail!("{ctx}: elevation должен быть none или admin");
        }
    }
    if let Some(timeout) = spec.timeout_ms {
        if !(1_000..=900_000).contains(&timeout) {
            bail!("{ctx}: timeoutMs должен быть в пределах 1000–900000");
        }
    }
    Ok(())
}

pub fn validate_manifest(manifest: &Manifest) -> Result<()> {
    let ctx = format!("module.json ({})", manifest.id);
    if manifest.schema_version != HUB_SCHEMA_VERSION {
        bail!("{ctx}: поддерживается только schemaVersion = {HUB_SCHEMA_VERSION} (внешние модули: program, tweak, driver)");
    }
    if !validate_module_id(&manifest.id) {
        bail!("{ctx}: некорректный id. Нужен reverse-DNS id из a-z, 0-9, точек, дефисов и подчёркиваний");
    }
    if !is_valid_kind(&manifest.kind) {
        bail!("{ctx}: kind должен быть program, tweak или driver");
    }
    if manifest.name.trim().is_empty() || manifest.name.chars().count() > 64 {
        bail!("{ctx}: имя модуля должно быть от 1 до 64 символов");
    }
    Version::parse(&manifest.version).with_context(|| format!("{ctx}: версия должна быть в формате SemVer, например 1.0.0"))?;
    if manifest.summary.chars().count() > 400 || manifest.description.chars().count() > 6_000 {
        bail!("{ctx}: слишком длинное описание");
    }
    if manifest.author.chars().count() > 80 || manifest.category.chars().count() > 40 {
        bail!("{ctx}: слишком длинное имя автора или категории");
    }
    if manifest.icon.chars().count() > 32 || !manifest.icon.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') {
        bail!("{ctx}: icon должен состоять из a-z, 0-9 и дефисов");
    }
    if !manifest.accent.is_empty() && !is_hex_color(&manifest.accent) {
        bail!("{ctx}: accent должен быть цветом #RRGGBB");
    }
    if !manifest.repo.is_empty() && normalize_repo(&manifest.repo).is_err() {
        bail!("{ctx}: repo должен быть в формате owner/repo");
    }
    if !manifest.homepage.is_empty() && !(manifest.homepage.starts_with("https://") || manifest.homepage.starts_with("http://")) {
        bail!("{ctx}: homepage должен начинаться с https:// или http://");
    }
    if let Some(min) = &manifest.min_hub_version {
        Version::parse(min).with_context(|| format!("{ctx}: minHubVersion должен быть SemVer"))?;
    }
    if !(1_000..=900_000).contains(&manifest.timeout_ms) {
        bail!("{ctx}: timeoutMs должен быть в пределах 1000–900000");
    }
    if manifest.permissions.len() > 16 || manifest.permissions.iter().any(|p| !valid_slug(p, 32)) {
        bail!("{ctx}: некорректный список permissions");
    }

    let check = |spec: &Option<CommandSpec>, label: &str, required: bool| -> Result<()> {
        if let Some(spec) = spec {
            validate_command_spec(spec, manifest, label)?;
        } else if required {
            bail!("{ctx}: для kind=\"{}\" обязательно поле {label}", manifest.kind);
        }
        Ok(())
    };
    match manifest.kind.as_str() {
        KIND_PROGRAM => {
            check(&manifest.run, "run", true)?;
            if manifest.apply.is_some() || manifest.revert.is_some() || manifest.install.is_some() || manifest.uninstall.is_some() {
                bail!("{ctx}: для kind=\"program\" разрешено только поле run");
            }
        }
        KIND_TWEAK => {
            check(&manifest.apply, "apply", true)?;
            check(&manifest.revert, "revert", true)?;
            if manifest.run.is_some() || manifest.install.is_some() || manifest.uninstall.is_some() {
                bail!("{ctx}: для kind=\"tweak\" разрешены только поля apply и revert");
            }
        }
        KIND_DRIVER => {
            check(&manifest.install, "install", true)?;
            check(&manifest.uninstall, "uninstall", true)?;
            if manifest.run.is_some() || manifest.apply.is_some() || manifest.revert.is_some() {
                bail!("{ctx}: для kind=\"driver\" разрешены только поля install и uninstall");
            }
        }
        _ => unreachable!(),
    }
    Ok(())
}

pub fn parse_manifest(text: &str) -> Result<Manifest> {
    let manifest: Manifest = serde_json::from_str(text).context("module.json не является корректным JSON-манифестом")?;
    validate_manifest(&manifest)?;
    Ok(manifest)
}

pub fn normalize_repo(input: &str) -> Result<String> {
    let mut value = input.trim();
    for prefix in ["https://github.com/", "http://github.com/", "https://www.github.com/", "github.com/"] {
        if let Some(rest) = value.strip_prefix(prefix) {
            value = rest;
            break;
        }
    }
    let value = value.trim_end_matches('/').trim_end_matches(".git");
    let parts: Vec<&str> = value.split('/').collect();
    if parts.len() != 2 {
        bail!("Укажите GitHub-репозиторий в формате owner/repo");
    }
    let valid_part = |part: &str| {
        !part.is_empty()
            && part.len() <= 100
            && part != "."
            && part != ".."
            && part.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.')
    };
    if !valid_part(parts[0]) || !valid_part(parts[1]) {
        bail!("Укажите GitHub-репозиторий в формате owner/repo");
    }
    Ok(format!("{}/{}", parts[0], parts[1]))
}

pub fn validate_branch(branch: &str) -> Result<()> {
    let branch = branch.trim();
    if branch.is_empty()
        || branch.len() > 100
        || branch.starts_with('/')
        || branch.ends_with('/')
        || branch.contains("..")
        || branch.contains("//")
        || branch.chars().any(|c| c.is_control() || c.is_whitespace() || c == '\\')
    {
        bail!("Некорректное имя ветки каталога");
    }
    Ok(())
}

pub fn tag_version(tag: &str) -> Result<Version> {
    Version::parse(tag.trim().trim_start_matches(['v', 'V']))
        .with_context(|| format!("Тег релиза «{tag}» не является SemVer-версией"))
}

pub fn is_compatible(manifest: &Manifest, hub_version: &str) -> bool {
    let Some(min) = &manifest.min_hub_version else { return true };
    match (Version::parse(min), Version::parse(hub_version)) {
        (Ok(min), Ok(current)) => current >= min,
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn manifest(kind: &str, extra: Value) -> Manifest {
        let mut base = serde_json::json!({
            "schemaVersion": 2,
            "id": "com.example.demo",
            "name": "Demo",
            "version": "1.0.0",
            "kind": kind
        });
        if let (Some(target), Some(extra)) = (base.as_object_mut(), extra.as_object()) {
            for (key, value) in extra {
                target.insert(key.clone(), value.clone());
            }
        }
        serde_json::from_value(base).unwrap()
    }

    #[test]
    fn module_ids_are_validated_against_traversal() {
        assert!(validate_module_id("com.example.clock"));
        assert!(validate_module_id("com.example.my-module_2"));
        for bad in ["", "clock", "../evil", "com..evil", "Com.Example", "com/example", ".com.example", "com.example."] {
            assert!(!validate_module_id(bad), "expected {bad:?} to be rejected");
        }
    }

    #[test]
    fn repos_are_normalized() {
        assert_eq!(normalize_repo("https://github.com/acme/clock.git").unwrap(), "acme/clock");
        assert_eq!(normalize_repo(" acme/clock/ ").unwrap(), "acme/clock");
        assert!(normalize_repo("acme").is_err());
        assert!(normalize_repo("https://gitlab.com/acme/clock").is_err());
        assert!(normalize_repo("acme/../evil").is_err());
    }

    #[test]
    fn kinds_require_the_right_hooks() {
        let program = manifest("program", serde_json::json!({ "run": { "command": "bin/app.exe" } }));
        validate_manifest(&program).unwrap();
        assert!(!program.uses_elevation());

        let missing_run = manifest("program", serde_json::json!({}));
        assert!(validate_manifest(&missing_run).is_err());

        let tweak = manifest(
            "tweak",
            serde_json::json!({
                "apply": { "command": "powershell.exe", "args": ["-File", "apply.ps1"] },
                "revert": { "command": "powershell.exe", "args": ["-File", "revert.ps1"] }
            }),
        );
        validate_manifest(&tweak).unwrap();
        assert!(!tweak.uses_elevation());

        let tweak_with_run = manifest(
            "tweak",
            serde_json::json!({
                "run": { "command": "x.exe" },
                "apply": { "command": "a.ps1" },
                "revert": { "command": "r.ps1" }
            }),
        );
        assert!(validate_manifest(&tweak_with_run).is_err());

        let driver = manifest(
            "driver",
            serde_json::json!({
                "install": { "command": "pnputil.exe", "args": ["/add-driver", "driver\\demo.inf", "/install"] },
                "uninstall": { "command": "powershell.exe", "args": ["-File", "uninstall.ps1"] }
            }),
        );
        validate_manifest(&driver).unwrap();
        assert!(driver.uses_elevation(), "driver hooks are admin by default");

        let bad_elevation = manifest(
            "program",
            serde_json::json!({ "run": { "command": "x.exe", "elevation": "root" } }),
        );
        assert!(validate_manifest(&bad_elevation).is_err());
    }

    #[test]
    fn only_schema_v2_is_accepted() {
        let old = serde_json::json!({
            "schemaVersion": 1,
            "id": "com.example.old",
            "name": "Old",
            "version": "1.0.0",
            "runtime": { "command": "node", "args": ["index.mjs"] }
        });
        assert!(parse_manifest(&old.to_string()).is_err());
    }
}
