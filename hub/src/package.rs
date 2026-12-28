use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, Cursor, Read, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use anyhow::{bail, Context, Result};
use chrono::{DateTime, SecondsFormat, Utc};
use zip::ZipArchive;

use crate::models::{parse_manifest, validate_module_id, Manifest};
use crate::paths::{unix_millis_now, AppPaths};

pub const MAX_ZIP_ENTRIES: usize = 2_000;
pub const MAX_EXTRACTED_BYTES: u64 = 250 * 1024 * 1024;
pub const MAX_SINGLE_FILE_BYTES: u64 = 80 * 1024 * 1024;

#[derive(Debug, Clone)]
pub struct InstalledModule {
    pub manifest: Manifest,
    pub dir: PathBuf,
    pub installed_at: Option<String>,
}

pub struct PreparedPackage {
    pub staging_dir: PathBuf,
    pub manifest: Manifest,
}

impl PreparedPackage {
    pub fn discard(&self) {
        let _ = fs::remove_dir_all(&self.staging_dir);
    }
}

pub fn scan_installed(paths: &AppPaths) -> Vec<InstalledModule> {
    let mut modules = Vec::new();
    let Ok(read_dir) = fs::read_dir(&paths.modules_dir) else {
        return modules;
    };
    for entry in read_dir.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') || name.ends_with(".backup") {
            continue;
        }
        let dir = entry.path();
        if !dir.is_dir() {
            continue;
        }
        let manifest_path = dir.join("module.json");
        let Ok(text) = fs::read_to_string(&manifest_path) else {
            append_hub_log(paths, &format!("Пропущен каталог без module.json: {}", dir.display()));
            continue;
        };
        let manifest = match parse_manifest(&text) {
            Ok(manifest) => manifest,
            Err(error) => {
                append_hub_log(paths, &format!("Пропущен некорректный модуль {}: {error:#}", dir.display()));
                continue;
            }
        };
        if manifest.id != name {
            append_hub_log(paths, &format!("id модуля ({}) не совпадает с именем каталога ({name})", manifest.id));
            continue;
        }
        let installed_at = fs::metadata(&dir)
            .and_then(|meta| meta.modified())
            .ok()
            .map(system_time_to_rfc3339);
        modules.push(InstalledModule { manifest, dir, installed_at });
    }
    modules.sort_by(|a, b| a.manifest.id.cmp(&b.manifest.id));
    modules
}

pub fn system_time_to_rfc3339(time: SystemTime) -> String {
    let datetime: DateTime<Utc> = time.into();
    datetime.to_rfc3339_opts(SecondsFormat::Secs, true)
}

fn sanitize_relative(entry_name: &str, enclosed: &Path) -> Result<PathBuf> {
    if entry_name.contains('\0') {
        bail!("Архив содержит недопустимое имя файла");
    }
    let mut clean = PathBuf::new();
    for component in enclosed.components() {
        use std::path::Component;
        match component {
            Component::Normal(part) => clean.push(part),
            _ => bail!("Архив содержит небезопасный путь: {entry_name}"),
        }
    }
    if clean.as_os_str().is_empty() {
        bail!("Архив содержит пустой путь");
    }
    Ok(clean)
}

/// Safely extracts a `.dhmod` ZIP archive into a fresh staging directory inside
/// the modules folder. Rejects path traversal, symlinks, oversized archives and
/// duplicate entries. The caller must call `discard()` on failure or move the
/// directory into place after validation.
pub fn prepare_package(paths: &AppPaths, bytes: &[u8], expected_id: Option<&str>) -> Result<PreparedPackage> {
    let mut archive = ZipArchive::new(Cursor::new(bytes)).context("Файл модуля не является корректным ZIP-архивом")?;
    if archive.len() == 0 {
        bail!("Архив модуля пуст");
    }
    if archive.len() > MAX_ZIP_ENTRIES {
        bail!("В архиве слишком много файлов (лимит {MAX_ZIP_ENTRIES})");
    }
    let staging_dir = paths
        .modules_dir
        .join(format!(".staging-{}-{}", std::process::id(), unix_millis_now()));
    let _ = fs::remove_dir_all(&staging_dir);
    fs::create_dir_all(&staging_dir).context("Не удалось создать временный каталог установки")?;

    let result = (|| -> Result<Manifest> {
        let mut total_written: u64 = 0;
        let mut seen_files: HashSet<PathBuf> = HashSet::new();
        for index in 0..archive.len() {
            let mut file = archive
                .by_index(index)
                .with_context(|| format!("Повреждённый элемент архива #{index}"))?;
            let raw_name = file.name().to_string();
            let Some(enclosed) = file.enclosed_name() else {
                bail!("Архив содержит небезопасный путь: {raw_name}");
            };
            let relative = sanitize_relative(&raw_name, &enclosed)?;
            let first = relative.components().next().map(|c| c.as_os_str().to_string_lossy().to_string());
            if matches!(first.as_deref(), Some("__MACOSX")) || relative.file_name().is_some_and(|n| n == ".DS_Store") {
                continue;
            }
            if let Some(mode) = file.unix_mode() {
                if mode & 0o170000 == 0o120000 {
                    bail!("Архив содержит символическую ссылку ({raw_name}) — такие пакеты запрещены");
                }
            }
            let out_path = staging_dir.join(&relative);
            if file.is_dir() {
                fs::create_dir_all(&out_path)?;
                continue;
            }
            if !seen_files.insert(relative.clone()) {
                bail!("Архив содержит повторяющийся файл: {raw_name}");
            }
            if let Some(parent) = out_path.parent() {
                fs::create_dir_all(parent)?;
            }
            let declared = file.size();
            if declared > MAX_SINGLE_FILE_BYTES {
                bail!("Файл {raw_name} слишком большой");
            }
            let mut out = File::create(&out_path).with_context(|| format!("Не удалось создать файл {}", out_path.display()))?;
            let remaining = MAX_EXTRACTED_BYTES.saturating_sub(total_written);
            if remaining == 0 {
                bail!("Распакованный размер модуля превышает лимит {} МБ", MAX_EXTRACTED_BYTES / 1_048_576);
            }
            let copy_limit = remaining.min(MAX_SINGLE_FILE_BYTES);
            let copied = io::copy(&mut (&mut file).take(copy_limit + 1), &mut out)
                .with_context(|| format!("Ошибка распаковки {raw_name}"))?;
            if copied > copy_limit {
                bail!("Распакованный размер модуля превышает допустимый лимит");
            }
            out.flush()?;
            total_written += copied;
        }

        let manifest_path = staging_dir.join("module.json");
        if !manifest_path.is_file() {
            bail!("В корне архива нет module.json. Упакуйте содержимое папки модуля, а не саму папку");
        }
        let manifest_text = fs::read_to_string(&manifest_path).context("Не удалось прочитать module.json из архива")?;
        let manifest = parse_manifest(&manifest_text)?;
        if let Some(expected) = expected_id {
            if manifest.id != expected {
                bail!(
                    "Пакет содержит модуль «{}», а ожидался «{expected}». Проверьте, что скачан правильный релиз.",
                    manifest.id
                );
            }
        }
        Ok(manifest)
    })();

    match result {
        Ok(manifest) => Ok(PreparedPackage { staging_dir, manifest }),
        Err(error) => {
            let _ = fs::remove_dir_all(&staging_dir);
            Err(error)
        }
    }
}

/// Repairs the modules directory after an interrupted installation:
/// incomplete staging directories are removed, and an orphaned `.backup`
/// directory is restored if the live module directory is missing.
pub fn recover_stale_installations(paths: &AppPaths) -> Vec<String> {
    let mut notes = Vec::new();
    let Ok(read_dir) = fs::read_dir(&paths.modules_dir) else {
        return notes;
    };
    for entry in read_dir.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        let path = entry.path();
        if name.starts_with(".staging-") && path.is_dir() {
            let _ = fs::remove_dir_all(&path);
            notes.push(format!("Удалён незавершённый staging-каталог {name}"));
        }
    }
    for entry in fs::read_dir(&paths.modules_dir).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        let Some(id) = name.strip_suffix(".backup") else {
            continue;
        };
        let backup = entry.path();
        if !backup.is_dir() || !validate_module_id(id) {
            continue;
        }
        let live = paths.module_dir(id);
        if live.exists() {
            let _ = fs::remove_dir_all(&backup);
            notes.push(format!("Удалена устаревшая резервная копия {id}"));
        } else {
            match fs::rename(&backup, &live) {
                Ok(()) => notes.push(format!("Восстановлен модуль {id} из резервной копии")),
                Err(error) => notes.push(format!("Не удалось восстановить {id} из резервной копии: {error}")),
            }
        }
    }
    notes
}

pub fn append_hub_log(paths: &AppPaths, message: &str) {
    let line = format!("[{}] {message}\n", Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true));
    if let Ok(mut file) = fs::OpenOptions::new().create(true).append(true).open(paths.hub_log_file()) {
        let _ = file.write_all(line.as_bytes());
    }
}

/// Write bytes atomically into a file next to the final destination.
pub fn write_temp_file(dir: &Path, name: &str, bytes: &[u8]) -> Result<PathBuf> {
    fs::create_dir_all(dir)?;
    let path = dir.join(name);
    let tmp = dir.join(format!("{name}.part-{}", std::process::id()));
    fs::write(&tmp, bytes)?;
    if path.exists() {
        let _ = fs::remove_file(&path);
    }
    fs::rename(&tmp, &path)?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use zip::write::SimpleFileOptions;
    use zip::CompressionMethod;

    fn zip_with(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut cursor = Cursor::new(Vec::new());
        {
            let mut writer = zip::ZipWriter::new(&mut cursor);
            for (name, data) in files {
                let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
                writer.start_file(*name, options).unwrap();
                writer.write_all(data).unwrap();
            }
            writer.finish().unwrap();
        }
        cursor.into_inner()
    }

    fn test_paths() -> (tempfile::TempDir, AppPaths) {
        let dir = tempfile::tempdir().unwrap();
        let paths = AppPaths::from_root(dir.path().to_path_buf());
        paths.ensure().unwrap();
        (dir, paths)
    }

    const MANIFEST: &str = r#"{
      "schemaVersion": 2,
      "id": "com.example.demo",
      "name": "Demo",
      "version": "1.2.3",
      "kind": "program",
      "run": { "command": "node", "args": ["index.mjs"] }
    }"#;

    #[test]
    fn extracts_valid_package() {
        let (_guard, paths) = test_paths();
        let bytes = zip_with(&[("module.json", MANIFEST.as_bytes()), ("index.mjs", b"console.log('ok')")]);
        let prepared = prepare_package(&paths, &bytes, Some("com.example.demo")).unwrap();
        assert_eq!(prepared.manifest.version, "1.2.3");
        assert!(prepared.staging_dir.join("index.mjs").is_file());
        prepared.discard();
        assert!(!paths.modules_dir.join(prepared.staging_dir.file_name().unwrap()).exists());
    }

    #[test]
    fn rejects_path_traversal() {
        let (_guard, paths) = test_paths();
        let bytes = zip_with(&[("module.json", MANIFEST.as_bytes()), ("../escape.txt", b"nope")]);
        assert!(prepare_package(&paths, &bytes, None).is_err());
        assert!(!paths.root.join("escape.txt").exists());
    }

    #[test]
    fn rejects_nested_manifest_and_wrong_id() {
        let (_guard, paths) = test_paths();
        let nested = zip_with(&[("demo/module.json", MANIFEST.as_bytes())]);
        assert!(prepare_package(&paths, &nested, None).is_err());
        let good = zip_with(&[("module.json", MANIFEST.as_bytes())]);
        assert!(prepare_package(&paths, &good, Some("com.example.other")).is_err());
    }

    #[test]
    fn recovers_orphaned_backup() {
        let (_guard, paths) = test_paths();
        let backup = paths.modules_dir.join("com.example.demo.backup");
        fs::create_dir_all(&backup).unwrap();
        fs::write(backup.join("module.json"), MANIFEST).unwrap();
        let notes = recover_stale_installations(&paths);
        assert!(!notes.is_empty());
        assert!(paths.module_dir("com.example.demo").join("module.json").is_file());
        assert!(!backup.exists());
    }

    #[test]
    fn scan_reads_installed_modules() {
        let (_guard, paths) = test_paths();
        let dir = paths.module_dir("com.example.demo");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("module.json"), MANIFEST).unwrap();
        let installed = scan_installed(&paths);
        assert_eq!(installed.len(), 1);
        assert_eq!(installed[0].manifest.id, "com.example.demo");
    }
}
