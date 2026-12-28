use std::collections::HashSet;
use std::env;
use std::io::Read;
use std::time::Duration;

use anyhow::{anyhow, bail, Context, Result};
use semver::Version;
use sha2::{Digest, Sha256};

use crate::models::{
    is_hex_color, is_valid_kind, normalize_repo, tag_version, validate_branch, validate_module_id, CatalogFile, ReleaseAsset,
    ReleaseInfo, HUB_SCHEMA_VERSION,
};

pub const USER_AGENT: &str = concat!("DopeHub/", env!("CARGO_PKG_VERSION"));
pub const MAX_CATALOG_BYTES: u64 = 1_500_000;
pub const MAX_TEXT_ASSET_BYTES: u64 = 1_000_000;
pub const MAX_PACKAGE_BYTES: u64 = 80 * 1024 * 1024;
pub const MAX_HUB_BYTES: u64 = 150 * 1024 * 1024;

#[derive(Clone)]
pub struct GitHub {
    agent: ureq::Agent,
    api_base: String,
    raw_base: String,
    token: Option<String>,
}

impl GitHub {
    pub fn new(token: Option<&str>) -> Self {
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(12))
            .timeout_read(Duration::from_secs(45))
            .timeout_write(Duration::from_secs(20))
            .build();
        let api_base = env::var("DOPE_HUB_GITHUB_API")
            .ok()
            .filter(|v| allowed_base_url(v))
            .unwrap_or_else(|| "https://api.github.com".to_string())
            .trim_end_matches('/')
            .to_string();
        let raw_base = env::var("DOPE_HUB_RAW_BASE")
            .ok()
            .filter(|v| allowed_base_url(v))
            .unwrap_or_else(|| "https://raw.githubusercontent.com".to_string())
            .trim_end_matches('/')
            .to_string();
        let token = token.map(str::trim).filter(|t| !t.is_empty()).map(str::to_string);
        Self { agent, api_base, raw_base, token }
    }

    fn auth_header(&self) -> Option<String> {
        self.token.as_ref().map(|t| format!("Bearer {t}"))
    }

    fn map_transport_error(&self, error: ureq::Error, url: &str) -> anyhow::Error {
        match error {
            ureq::Error::Status(code, response) => {
                let body = response.into_string().unwrap_or_default();
                http_error(code, &body)
            }
            ureq::Error::Transport(transport) => {
                let _ = url;
                anyhow!("Нет соединения с GitHub или сервером обновлений: {transport}")
            }
        }
    }

    fn get_bytes_with_auth(&self, url: &str, max_bytes: u64, accept: &str, with_auth: bool) -> Result<Vec<u8>> {
        ensure_allowed_download_url(url)?;
        let mut request = self
            .agent
            .get(url)
            .set("User-Agent", USER_AGENT)
            .set("Accept", accept);
        if with_auth {
            if let Some(auth) = self.auth_header() {
                request = request
                    .set("Authorization", &auth)
                    .set("X-GitHub-Api-Version", "2022-11-28");
            }
        }
        let response = request.call().map_err(|error| self.map_transport_error(error, url))?;
        if let Some(length) = response.header("Content-Length").and_then(|v| v.parse::<u64>().ok()) {
            if length > max_bytes {
                bail!("Файл слишком большой ({} МБ, лимит {} МБ)", length / 1_048_576, max_bytes / 1_048_576);
            }
        }
        let mut bytes = Vec::new();
        response
            .into_reader()
            .take(max_bytes.saturating_add(1))
            .read_to_end(&mut bytes)
            .context("Не удалось прочитать ответ сервера")?;
        if bytes.len() as u64 > max_bytes {
            bail!("Файл превышает допустимый размер ({} МБ)", max_bytes / 1_048_576);
        }
        Ok(bytes)
    }

    pub fn get_api_json(&self, url: &str) -> Result<serde_json::Value> {
        let bytes = self.get_bytes_with_auth(url, MAX_CATALOG_BYTES, "application/vnd.github+json", true)?;
        serde_json::from_slice(&bytes).context("GitHub вернул некорректный JSON")
    }

    pub fn latest_release(&self, repo: &str) -> Result<ReleaseInfo> {
        let repo = normalize_repo(repo)?;
        let url = format!("{}/repos/{repo}/releases/latest", self.api_base);
        let value = self.get_api_json(&url)?;
        let release: ReleaseInfo = serde_json::from_value(value).context("Некорректный ответ GitHub о релизе")?;
        if release.tag_name.trim().is_empty() {
            bail!("В последнем релизе {repo} не указан тег версии");
        }
        Ok(release)
    }

    pub fn fetch_catalog(&self, repo: &str, branch: &str) -> Result<CatalogFile> {
        let repo = normalize_repo(repo)?;
        validate_branch(branch)?;
        let url = format!("{}/{repo}/{}/catalog.json", self.raw_base, branch.trim());
        let bytes = self.get_bytes_with_auth(&url, MAX_CATALOG_BYTES, "application/json", false).map_err(|error| {
            anyhow!(
                "Не удалось загрузить каталог {repo} (ветка {}): {error}. Проверьте, что в корне ветки лежит catalog.json",
                branch.trim()
            )
        })?;
        let file: CatalogFile = serde_json::from_slice(&bytes).context("catalog.json не является корректным JSON")?;
        validate_catalog_file(file)
    }

    pub fn download_asset(&self, url: &str, max_bytes: u64) -> Result<Vec<u8>> {
        self.get_bytes_with_auth(url, max_bytes, "application/octet-stream", false)
    }
}

fn allowed_base_url(value: &str) -> bool {
    let value = value.trim();
    value.starts_with("https://") || value.starts_with("http://127.0.0.1") || value.starts_with("http://localhost")
}

pub fn ensure_allowed_download_url(url: &str) -> Result<()> {
    let url = url.trim();
    if url.starts_with("https://") || url.starts_with("http://127.0.0.1") || url.starts_with("http://localhost") {
        Ok(())
    } else {
        bail!("Источник обновления использует недопустимую схему: разрешены только HTTPS и локальные тестовые адреса")
    }
}

fn http_error(code: u16, body: &str) -> anyhow::Error {
    let lower = body.to_ascii_lowercase();
    let rate_limited = (code == 403 || code == 429) && (lower.contains("rate limit") || lower.contains("secondary rate"));
    if rate_limited {
        anyhow!("Лимит запросов GitHub исчерпан. Укажите GitHub token в настройках или повторите позже (HTTP {code}).")
    } else {
        match code {
            401 => anyhow!("GitHub отклонил авторизацию (401). Проверьте GitHub token в настройках."),
            403 => anyhow!("Доступ запрещён (403). Для приватных репозиториев нужен token с доступом к репозиторию."),
            404 => anyhow!("Репозиторий или релиз не найден (404). Проверьте owner/repo и что опубликован релиз."),
            429 => anyhow!("Слишком много запросов к GitHub (429). Повторите позже."),
            _ => anyhow!("Сервер обновлений вернул ошибку HTTP {code}."),
        }
    }
}

pub fn validate_catalog_file(mut file: CatalogFile) -> Result<CatalogFile> {
    if file.schema_version != HUB_SCHEMA_VERSION {
        bail!("Каталог использует неподдерживаемую версию схемы {}", file.schema_version);
    }
    if file.modules.len() > 200 {
        bail!("В каталоге слишком много модулей (лимит 200)");
    }
    let mut seen = HashSet::new();
    for entry in &mut file.modules {
        if !validate_module_id(&entry.id) {
            bail!("Каталог содержит модуль с некорректным id «{}»", entry.id);
        }
        if !seen.insert(entry.id.clone()) {
            bail!("Каталог содержит повторяющийся модуль «{}»", entry.id);
        }
        if entry.name.trim().is_empty() || entry.name.chars().count() > 64 {
            bail!("Каталог: у модуля «{}» некорректное имя", entry.id);
        }
        if let Some(kind) = &entry.kind {
            if !is_valid_kind(kind) {
                bail!("Каталог: у модуля «{}» некорректный kind «{kind}» (ожидается program, tweak или driver)", entry.id);
            }
        }
        if entry.summary.chars().count() > 400 || entry.description.chars().count() > 6_000 {
            bail!("Каталог: у модуля «{}» слишком длинное описание", entry.id);
        }
        if entry.author.chars().count() > 80 || entry.category.chars().count() > 40 {
            bail!("Каталог: у модуля «{}» слишком длинное имя автора или категории", entry.id);
        }
        if !entry.icon.is_empty()
            && (entry.icon.len() > 32
                || !entry.icon.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'))
        {
            bail!("Каталог: у модуля «{}» некорректный icon", entry.id);
        }
        if !entry.accent.is_empty() && !is_hex_color(&entry.accent) {
            bail!("Каталог: у модуля «{}» некорректный accent", entry.id);
        }
        if !entry.repo.trim().is_empty() {
            entry.repo = normalize_repo(&entry.repo)
                .with_context(|| format!("Каталог: у модуля «{}» некорректный repo", entry.id))?;
        } else {
            entry.repo.clear();
        }
        if !entry.homepage.is_empty()
            && !(entry.homepage.starts_with("https://") || entry.homepage.starts_with("http://"))
        {
            bail!("Каталог: у модуля «{}» некорректный homepage", entry.id);
        }
        if let Some(version) = &entry.version {
            Version::parse(version).with_context(|| format!("Каталог: у модуля «{}» некорректная version", entry.id))?;
        }
    }
    Ok(file)
}

pub fn release_version(release: &ReleaseInfo) -> Result<Version> {
    tag_version(&release.tag_name)
}

pub fn pick_module_asset<'a>(release: &'a ReleaseInfo, module_id: &str) -> Result<&'a ReleaseAsset> {
    let candidates: Vec<&ReleaseAsset> = release.assets.iter().filter(|a| a.name.to_ascii_lowercase().ends_with(".dhmod")).collect();
    if candidates.is_empty() {
        bail!(
            "В релизе {} не найден файл модуля .dhmod. Опубликуйте пакет, собранный командой упаковки.",
            release.tag_name
        );
    }
    if candidates.len() == 1 {
        return Ok(candidates[0]);
    }
    let suffix = module_id.rsplit('.').next().unwrap_or(module_id).to_ascii_lowercase();
    let matching: Vec<&ReleaseAsset> = candidates
        .iter()
        .copied()
        .filter(|a| a.name.to_ascii_lowercase().contains(&suffix) || a.name.to_ascii_lowercase().contains(&module_id.to_ascii_lowercase()))
        .collect();
    if matching.len() == 1 {
        return Ok(matching[0]);
    }
    bail!("В релизе {} несколько файлов .dhmod. Оставьте один пакет модуля.", release.tag_name);
}

pub fn pick_hub_asset<'a>(release: &'a ReleaseInfo) -> Result<&'a ReleaseAsset> {
    let executables: Vec<&ReleaseAsset> = release
        .assets
        .iter()
        .filter(|a| a.name.to_ascii_lowercase().ends_with(".exe") && !a.name.to_ascii_lowercase().contains("setup"))
        .collect();
    if let Some(exact) = executables.iter().copied().find(|a| a.name.eq_ignore_ascii_case("DopeHub.exe")) {
        return Ok(exact);
    }
    if executables.len() == 1 {
        return Ok(executables[0]);
    }
    if executables.is_empty() {
        bail!("В релизе {} не найден исполняемый файл DopeHub.exe.", release.tag_name);
    }
    bail!("В релизе {} несколько .exe файлов. Для автообновления нужен один DopeHub.exe.", release.tag_name);
}

pub fn find_checksum_asset<'a>(release: &'a ReleaseInfo) -> Option<&'a ReleaseAsset> {
    release.assets.iter().find(|asset| {
        let name = asset.name.to_ascii_lowercase();
        name == "sha256sums.txt" || name == "checksums.txt" || name == "sha256sums" || name.ends_with(".sha256")
    })
}

/// Returns the lowercase hex sha256 for `filename` from a checksum file.
pub fn checksum_for(text: &str, filename: &str) -> Option<String> {
    let wanted = filename.rsplit(['/', '\\']).next().unwrap_or(filename).to_ascii_lowercase();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.splitn(2, char::is_whitespace);
        let hash = parts.next()?.trim();
        if hash.len() != 64 || !hash.chars().all(|c| c.is_ascii_hexdigit()) {
            continue;
        }
        let rest = parts.next()?.trim_start().trim_start_matches('*').trim();
        let name = rest.rsplit(['/', '\\']).next().unwrap_or(rest).to_ascii_lowercase();
        if name == wanted {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

/// Fetches `SHA256SUMS.txt` (or a compatible asset) and returns the checksum for `asset_name`.
pub fn fetch_expected_checksum(github: &GitHub, release: &ReleaseInfo, asset_name: &str) -> Result<String> {
    let Some(checksum_asset) = find_checksum_asset(release) else {
        bail!(
            "В релизе {} нет файла SHA256SUMS.txt. Без контрольной суммы обновление отклонено.",
            release.tag_name
        );
    };
    let bytes = github
        .download_asset(&checksum_asset.browser_download_url, MAX_TEXT_ASSET_BYTES)
        .context("Не удалось скачать SHA256SUMS.txt")?;
    let text = String::from_utf8_lossy(&bytes);
    checksum_for(&text, asset_name).ok_or_else(|| {
        anyhow!(
            "В {} нет контрольной суммы для файла {asset_name}. Пересоздайте файл в релизе.",
            checksum_asset.name
        )
    })
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut output = String::with_capacity(64);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut output, "{byte:02x}");
    }
    output
}

pub fn verify_checksum(bytes: &[u8], expected: &str, file_name: &str) -> Result<()> {
    let actual = sha256_hex(bytes);
    if actual.eq_ignore_ascii_case(expected.trim()) {
        Ok(())
    } else {
        bail!(
            "Контрольная сумма {file_name} не совпадает. Файл повреждён или подменён; установка отменена."
        )
    }
}

#[cfg(test)]
pub fn parse_checksums_text(text: &str) -> std::collections::HashMap<String, String> {
    let mut result = std::collections::HashMap::new();
    for line in text.lines() {
        let line = line.trim();
        if let Some((hash, rest)) = line.split_once(char::is_whitespace) {
            let hash = hash.trim();
            let rest = rest.trim_start().trim_start_matches('*').trim();
            if hash.len() == 64 && hash.chars().all(|c| c.is_ascii_hexdigit()) && !rest.is_empty() {
                result.insert(rest.rsplit(['/', '\\']).next().unwrap_or(rest).to_ascii_lowercase(), hash.to_ascii_lowercase());
            }
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asset(name: &str) -> ReleaseAsset {
        ReleaseAsset { name: name.into(), browser_download_url: format!("https://example.test/{name}"), size: 10 }
    }

    #[test]
    fn checksum_parser_accepts_common_formats() {
        let hash = "a".repeat(64);
        let text = format!("# generated\n{hash}  DopeHub.exe\n{} *dist/notes-1.0.0.dhmod\n", "b".repeat(64));
        assert_eq!(checksum_for(&text, "DopeHub.exe").unwrap(), hash);
        assert_eq!(checksum_for(&text, "notes-1.0.0.dhmod").unwrap(), "b".repeat(64));
        assert!(checksum_for(&text, "other.exe").is_none());
        let map = parse_checksums_text(&text);
        assert_eq!(map.get("dopehub.exe").unwrap(), &hash);
    }

    #[test]
    fn module_asset_picker_handles_multiple_packages() {
        let release = ReleaseInfo {
            tag_name: "v1.0.0".into(),
            name: None,
            body: None,
            published_at: None,
            html_url: None,
            assets: vec![asset("notes-1.0.0.dhmod"), asset("other-1.0.0.dhmod"), asset("SHA256SUMS.txt")],
        };
        assert_eq!(pick_module_asset(&release, "com.example.notes").unwrap().name, "notes-1.0.0.dhmod");
    }

    #[test]
    fn hub_asset_picker_prefers_canonical_exe() {
        let release = ReleaseInfo {
            tag_name: "v0.2.0".into(),
            name: None,
            body: None,
            published_at: None,
            html_url: None,
            assets: vec![asset("DopeHub.exe"), asset("DopeHub-Setup.exe")],
        };
        assert_eq!(pick_hub_asset(&release).unwrap().name, "DopeHub.exe");
    }

    #[test]
    fn rejects_insecure_download_urls() {
        assert!(ensure_allowed_download_url("http://evil.example/file.exe").is_err());
        assert!(ensure_allowed_download_url("file:///etc/passwd").is_err());
        assert!(ensure_allowed_download_url("https://github.com/file").is_ok());
        assert!(ensure_allowed_download_url("http://127.0.0.1:9000/file").is_ok());
    }

    /// Manual/network check: validates TLS, GitHub API JSON shape and asset
    /// parsing against a real public repository. Ignored by default so offline
    /// test runs stay green.
    #[test]
    #[ignore = "requires internet access to api.github.com"]
    fn live_github_release_shape_is_supported() {
        let github = GitHub::new(None);
        let release = github.latest_release("cli/cli").expect("real GitHub release should parse");
        assert!(!release.tag_name.is_empty());
        assert!(!release.assets.is_empty(), "cli/cli releases should have assets");
        assert!(release.assets.iter().any(|asset| !asset.browser_download_url.is_empty()));
    }
}
