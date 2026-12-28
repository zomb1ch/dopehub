use std::collections::{BTreeMap, HashSet};

use anyhow::{bail, Context, Result};
use semver::Version;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Number, Value};

pub const HUB_SCHEMA_VERSION: u32 = 1;
pub const DEFAULT_TIMEOUT_MS: u64 = 15_000;

fn default_timeout() -> u64 {
    DEFAULT_TIMEOUT_MS
}

fn default_true() -> bool {
    true
}

fn default_interval() -> u64 {
    6
}

fn default_idle() -> u64 {
    10
}

fn default_branch() -> String {
    "main".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SelectOption {
    pub value: String,
    pub label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FieldDef {
    pub key: String,
    pub label: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub default: Option<Value>,
    #[serde(default)]
    pub options: Vec<SelectOption>,
    #[serde(default)]
    pub min: Option<f64>,
    #[serde(default)]
    pub max: Option<f64>,
    #[serde(default)]
    pub step: Option<f64>,
    #[serde(default)]
    pub placeholder: Option<String>,
    #[serde(default)]
    pub unit: Option<String>,
    #[serde(default)]
    pub required: bool,
    #[serde(default)]
    pub rows: Option<u32>,
    #[serde(default)]
    pub max_length: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActionDef {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub style: Option<String>,
    #[serde(default)]
    pub confirm: Option<String>,
    #[serde(default)]
    pub inputs: Vec<FieldDef>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeSpec {
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    #[serde(default = "default_schema")]
    pub schema_version: u32,
    pub id: String,
    pub name: String,
    pub version: String,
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
    pub runtime: RuntimeSpec,
    #[serde(default = "default_timeout")]
    pub timeout_ms: u64,
    #[serde(default)]
    pub permissions: Vec<String>,
    #[serde(default)]
    pub settings: Vec<FieldDef>,
    #[serde(default)]
    pub actions: Vec<ActionDef>,
}

fn default_schema() -> u32 {
    HUB_SCHEMA_VERSION
}

impl Manifest {
    pub fn timeout(&self) -> u64 {
        if self.timeout_ms == 0 {
            DEFAULT_TIMEOUT_MS
        } else {
            self.timeout_ms
        }
    }

    pub fn version_parsed(&self) -> Result<Version> {
        Version::parse(&self.version).with_context(|| format!("Некорректная версия модуля «{}»", self.version))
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
    #[serde(default = "default_idle")]
    pub runtime_idle_minutes: u64,
    #[serde(default)]
    pub github_token: String,
    #[serde(default)]
    pub seeded_demos: bool,
    #[serde(default)]
    pub enabled: BTreeMap<String, bool>,
    #[serde(default)]
    pub module_settings: BTreeMap<String, BTreeMap<String, Value>>,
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
            runtime_idle_minutes: default_idle(),
            github_token: String::new(),
            seeded_demos: false,
            enabled: BTreeMap::new(),
            module_settings: BTreeMap::new(),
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
    /// running | stopped | error
    pub process: String,
    pub pid: Option<u32>,
    pub started_at: Option<String>,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModuleView {
    pub id: String,
    pub name: String,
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
    /// notInstalled | disabled | idle | running | error | incompatible
    pub status: String,
    pub runtime: RuntimeView,
    pub settings_schema: Vec<FieldDef>,
    pub actions: Vec<ActionDef>,
    pub settings: BTreeMap<String, Value>,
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
    pub runtime_idle_minutes: Option<u64>,
    pub github_token: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ActionResponse {
    pub message: Option<String>,
    pub panel: Option<Value>,
    pub panel_error: Option<String>,
}

// ---------------------------------------------------------------------------
// Validation and normalisation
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

fn valid_key(key: &str) -> bool {
    let mut chars = key.chars();
    let Some(first) = chars.next() else { return false };
    (first.is_ascii_lowercase())
        && key.len() <= 48
        && key.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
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

pub fn default_value_for(field: &FieldDef) -> Value {
    if let Some(default) = &field.default {
        return default.clone();
    }
    match field.kind.as_str() {
        "toggle" => Value::Bool(false),
        "number" | "range" => {
            let n = field.min.unwrap_or(0.0);
            number_value(n, n.fract() == 0.0)
        }
        "select" => field.options.first().map(|o| Value::String(o.value.clone())).unwrap_or(Value::Null),
        "color" => Value::String("#C8F560".to_string()),
        _ => Value::String(String::new()),
    }
}

fn number_value(value: f64, prefer_integer: bool) -> Value {
    if prefer_integer && value.fract() == 0.0 && value >= i64::MIN as f64 && value <= i64::MAX as f64 {
        Value::Number(Number::from(value as i64))
    } else {
        Number::from_f64(value).map(Value::Number).unwrap_or(Value::Null)
    }
}

pub fn validate_and_normalize_field(field: &FieldDef, value: &Value) -> std::result::Result<Value, String> {
    let label = if field.label.is_empty() { &field.key } else { &field.label };
    match field.kind.as_str() {
        "toggle" => value.as_bool().map(Value::Bool).ok_or_else(|| format!("Поле «{label}» должно быть переключателем")),
        "text" | "textarea" | "password" => {
            let Some(text) = value.as_str() else {
                return Err(format!("Поле «{label}» должно быть строкой"));
            };
            let limit = field.max_length.unwrap_or(match field.kind.as_str() {
                "textarea" => 20_000,
                "password" => 1_024,
                _ => 4_000,
            });
            if text.chars().count() > limit {
                return Err(format!("Поле «{label}» длиннее {limit} символов"));
            }
            if text.contains('\0') {
                return Err(format!("Поле «{label}» содержит недопустимый символ"));
            }
            Ok(Value::String(text.to_string()))
        }
        "number" | "range" => {
            let Some(number) = value.as_f64() else {
                return Err(format!("Поле «{label}» должно быть числом"));
            };
            if !number.is_finite() {
                return Err(format!("Поле «{label}» должно быть конечным числом"));
            }
            if field.kind == "range" && (field.min.is_none() || field.max.is_none()) {
                return Err(format!("Для диапазона «{label}» не заданы min/max"));
            }
            if let Some(min) = field.min {
                if number < min {
                    return Err(format!("Значение поля «{label}» меньше минимума ({min})"));
                }
            }
            if let Some(max) = field.max {
                if number > max {
                    return Err(format!("Значение поля «{label}» больше максимума ({max})"));
                }
            }
            if let Some(step) = field.step {
                if step <= 0.0 {
                    return Err(format!("Шаг поля «{label}» должен быть положительным"));
                }
                let base = field.min.unwrap_or(0.0);
                let steps = (number - base) / step;
                if (steps - steps.round()).abs() > 1e-6 {
                    return Err(format!("Значение поля «{label}» не кратно шагу {step}"));
                }
            }
            let prefer_integer = field.step.map(|s| s.fract() == 0.0).unwrap_or(value.is_i64() || value.is_u64());
            Ok(number_value(number, prefer_integer))
        }
        "select" => {
            let Some(text) = value.as_str() else {
                return Err(format!("Поле «{label}» должно быть строкой"));
            };
            if field.options.iter().any(|o| o.value == text) {
                Ok(Value::String(text.to_string()))
            } else {
                Err(format!("Недопустимое значение поля «{label}»"))
            }
        }
        "color" => {
            let Some(text) = value.as_str() else {
                return Err(format!("Поле «{label}» должно быть цветом"));
            };
            if is_hex_color(text) {
                Ok(Value::String(text.to_string()))
            } else {
                Err(format!("Поле «{label}» должно быть цветом в формате #RRGGBB"))
            }
        }
        other => Err(format!("Неизвестный тип поля «{other}»")),
    }
}

pub fn normalize_settings(manifest: &Manifest, stored: Option<&BTreeMap<String, Value>>) -> BTreeMap<String, Value> {
    let mut result = BTreeMap::new();
    for field in &manifest.settings {
        let value = stored
            .and_then(|map| map.get(&field.key))
            .and_then(|value| validate_and_normalize_field(field, value).ok())
            .unwrap_or_else(|| default_value_for(field));
        result.insert(field.key.clone(), value);
    }
    result
}

pub fn build_action_inputs(action: &ActionDef, provided: &Map<String, Value>) -> Result<Map<String, Value>> {
    let mut result = Map::new();
    for field in &action.inputs {
        let raw = provided.get(&field.key).filter(|v| !v.is_null());
        let value = match raw {
            Some(value) => validate_and_normalize_field(field, value).map_err(|e| anyhow::anyhow!(e))?,
            None => default_value_for(field),
        };
        if field.required {
            let empty = match &value {
                Value::String(s) => s.trim().is_empty(),
                Value::Null => true,
                _ => false,
            };
            if empty {
                bail!("Заполните обязательное поле «{}»", field.label);
            }
        }
        result.insert(field.key.clone(), value);
    }
    Ok(result)
}

fn validate_field_def(field: &FieldDef, context: &str) -> Result<()> {
    if !valid_key(&field.key) {
        bail!("{context}: ключ «{}» должен содержать только a-z, 0-9 и _ и начинаться с буквы", field.key);
    }
    if field.label.trim().is_empty() || field.label.chars().count() > 100 {
        bail!("{context}: поле «{}» должно иметь название (до 100 символов)", field.key);
    }
    if let Some(desc) = &field.description {
        if desc.chars().count() > 500 {
            bail!("{context}: описание поля «{}» слишком длинное", field.key);
        }
    }
    match field.kind.as_str() {
        "toggle" | "text" | "textarea" | "password" | "number" | "range" | "select" | "color" => {}
        other => bail!("{context}: неизвестный тип поля «{other}»"),
    }
    if field.kind == "select" {
        if field.options.is_empty() || field.options.len() > 64 {
            bail!("{context}: select-поле «{}» должно иметь от 1 до 64 вариантов", field.key);
        }
        let mut seen = HashSet::new();
        for option in &field.options {
            if option.value.is_empty() || option.value.len() > 100 || option.label.chars().count() > 100 {
                bail!("{context}: некорректный вариант в поле «{}»", field.key);
            }
            if !seen.insert(option.value.clone()) {
                bail!("{context}: повторяющийся вариант «{}» в поле «{}»", option.value, field.key);
            }
        }
    }
    if field.kind == "range" {
        let (Some(min), Some(max)) = (field.min, field.max) else {
            bail!("{context}: range-поле «{}» должно задавать min и max", field.key);
        };
        if !min.is_finite() || !max.is_finite() || min > max {
            bail!("{context}: некорректные границы range-поля «{}»", field.key);
        }
        if let Some(step) = field.step {
            if !step.is_finite() || step <= 0.0 || step > max - min {
                bail!("{context}: некорректный шаг range-поля «{}»", field.key);
            }
        }
    }
    if let Some(default) = &field.default {
        if let Err(error) = validate_and_normalize_field(field, default) {
            bail!("{context}: значение по умолчанию поля «{}» некорректно: {error}", field.key);
        }
    }
    Ok(())
}

pub fn validate_manifest(manifest: &Manifest) -> Result<()> {
    let ctx = format!("module.json ({})", manifest.id);
    if manifest.schema_version != HUB_SCHEMA_VERSION {
        bail!("{ctx}: поддерживается только schemaVersion = {HUB_SCHEMA_VERSION}");
    }
    if !validate_module_id(&manifest.id) {
        bail!("{ctx}: некорректный id. Нужен reverse-DNS id из a-z, 0-9, точек, дефисов и подчёркиваний, например com.example.notes");
    }
    if manifest.name.trim().is_empty() || manifest.name.chars().count() > 64 {
        bail!("{ctx}: имя модуля должно быть от 1 до 64 символов");
    }
    Version::parse(&manifest.version).with_context(|| format!("{ctx}: версия должна быть в формате SemVer, например 1.0.0"))?;
    if manifest.summary.chars().count() > 400 {
        bail!("{ctx}: summary длиннее 400 символов");
    }
    if manifest.description.chars().count() > 6_000 {
        bail!("{ctx}: description длиннее 6000 символов");
    }
    if manifest.author.chars().count() > 80 || manifest.category.chars().count() > 40 {
        bail!("{ctx}: слишком длинное имя автора или категории");
    }
    if manifest.icon.chars().count() > 32 || !manifest.icon.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') {
        bail!("{ctx}: icon должен состоять из a-z, 0-9 и дефисов");
    }
    if !manifest.accent.is_empty() && !is_hex_color(&manifest.accent) {
        bail!("{ctx}: accent должен быть цветом в формате #RRGGBB");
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
    if manifest.runtime.command.trim().is_empty() || manifest.runtime.command.len() > 260 {
        bail!("{ctx}: runtime.command не задан или слишком длинный");
    }
    if manifest.runtime.command.chars().any(|c| c.is_control() || c == '\0') {
        bail!("{ctx}: runtime.command содержит недопустимые символы");
    }
    if manifest.runtime.args.len() > 32 || manifest.runtime.args.iter().any(|a| a.len() > 2048 || a.contains('\0')) {
        bail!("{ctx}: слишком много или слишком длинные runtime.args");
    }
    if manifest.runtime.env.len() > 32 {
        bail!("{ctx}: слишком много переменных runtime.env");
    }
    for (key, value) in &manifest.runtime.env {
        if key.is_empty() || key.len() > 80 || !key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            bail!("{ctx}: некорректное имя переменной окружения «{key}»");
        }
        if value.len() > 4096 || value.contains('\0') {
            bail!("{ctx}: слишком длинное значение переменной «{key}»");
        }
    }
    if manifest.timeout_ms < 1_000 || manifest.timeout_ms > 120_000 {
        bail!("{ctx}: timeoutMs должен быть в пределах 1000–120000");
    }
    if manifest.permissions.len() > 16 {
        bail!("{ctx}: не более 16 permissions");
    }
    for permission in &manifest.permissions {
        if !valid_slug(permission, 32) {
            bail!("{ctx}: некорректное имя permission «{permission}»");
        }
    }
    let mut setting_keys = HashSet::new();
    for field in &manifest.settings {
        validate_field_def(field, &format!("{ctx}, settings"))?;
        if !setting_keys.insert(field.key.clone()) {
            bail!("{ctx}: повторяющийся ключ настройки «{}»", field.key);
        }
    }
    let mut action_ids = HashSet::new();
    for action in &manifest.actions {
        if !valid_slug(&action.id, 48) {
            bail!("{ctx}: некорректный id действия «{}»", action.id);
        }
        if !action_ids.insert(action.id.clone()) {
            bail!("{ctx}: повторяющийся id действия «{}»", action.id);
        }
        if action.label.trim().is_empty() || action.label.chars().count() > 60 {
            bail!("{ctx}: название действия «{}» должно быть от 1 до 60 символов", action.id);
        }
        if let Some(style) = &action.style {
            if !matches!(style.as_str(), "primary" | "secondary" | "danger") {
                bail!("{ctx}: style действия «{}» должен быть primary, secondary или danger", action.id);
            }
        }
        if let Some(confirm) = &action.confirm {
            if confirm.chars().count() > 240 {
                bail!("{ctx}: confirm действия «{}» слишком длинный", action.id);
            }
        }
        if action.inputs.len() > 16 {
            bail!("{ctx}: у действия «{}» слишком много полей", action.id);
        }
        let mut input_keys = HashSet::new();
        for field in &action.inputs {
            validate_field_def(field, &format!("{ctx}, action {}", action.id))?;
            if !input_keys.insert(field.key.clone()) {
                bail!("{ctx}: повторяющееся поле «{}» в действии «{}»", field.key, action.id);
            }
        }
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

fn valid_tag_version(tag: &str) -> Result<Version> {
    Version::parse(tag.trim().trim_start_matches(['v', 'V']))
        .with_context(|| format!("Тег релиза «{tag}» не является SemVer-версией"))
}

pub fn tag_version(tag: &str) -> Result<Version> {
    valid_tag_version(tag)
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

    #[test]
    fn module_ids_are_validated_against_traversal() {
        assert!(validate_module_id("com.example.notes"));
        assert!(validate_module_id("com.example.my-module_2"));
        for bad in ["", "notes", "../evil", "com..evil", "Com.Example", "com/example", ".com.example", "com.example."] {
            assert!(!validate_module_id(bad), "expected {bad:?} to be rejected");
        }
    }

    #[test]
    fn repos_are_normalized() {
        assert_eq!(normalize_repo("https://github.com/acme/notes.git").unwrap(), "acme/notes");
        assert_eq!(normalize_repo(" acme/notes/ ").unwrap(), "acme/notes");
        assert!(normalize_repo("acme").is_err());
        assert!(normalize_repo("https://gitlab.com/acme/notes").is_err());
        assert!(normalize_repo("acme/../evil").is_err());
    }

    #[test]
    fn field_validation_clamps_by_rejecting() {
        let range = FieldDef {
            key: "count".into(),
            label: "Количество".into(),
            description: None,
            kind: "range".into(),
            default: Some(Value::from(4)),
            options: vec![],
            min: Some(2.0),
            max: Some(8.0),
            step: Some(1.0),
            placeholder: None,
            unit: None,
            required: false,
            rows: None,
            max_length: None,
        };
        assert_eq!(validate_and_normalize_field(&range, &Value::from(5)).unwrap(), Value::from(5));
        assert!(validate_and_normalize_field(&range, &Value::from(1)).is_err());
        assert!(validate_and_normalize_field(&range, &Value::from(9)).is_err());
        let select = FieldDef { kind: "select".into(), options: vec![SelectOption { value: "a".into(), label: "A".into() }], ..range.clone() };
        assert!(validate_and_normalize_field(&select, &Value::from("a")).is_ok());
        assert!(validate_and_normalize_field(&select, &Value::from("b")).is_err());
    }

    #[test]
    fn action_inputs_fill_defaults_and_require_fields() {
        let action = ActionDef {
            id: "add".into(),
            label: "Add".into(),
            description: None,
            icon: None,
            style: None,
            confirm: None,
            inputs: vec![FieldDef {
                key: "text".into(),
                label: "Текст".into(),
                description: None,
                kind: "text".into(),
                default: None,
                options: vec![],
                min: None,
                max: None,
                step: None,
                placeholder: None,
                unit: None,
                required: true,
                rows: None,
                max_length: Some(100),
            }],
        };
        let mut map = Map::new();
        assert!(build_action_inputs(&action, &map).is_err());
        map.insert("text".into(), Value::from("hello"));
        let inputs = build_action_inputs(&action, &map).unwrap();
        assert_eq!(inputs["text"], Value::from("hello"));
    }
}
