use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

#[derive(Debug, Clone)]
pub struct AppPaths {
    pub root: PathBuf,
    pub config_file: PathBuf,
    pub catalog_cache_file: PathBuf,
    pub modules_dir: PathBuf,
    pub module_data_dir: PathBuf,
    pub downloads_dir: PathBuf,
    pub updates_dir: PathBuf,
    pub logs_dir: PathBuf,
    pub module_logs_dir: PathBuf,
    pub guide_dir: PathBuf,
}

impl AppPaths {
    pub fn discover() -> Result<Self> {
        let root = resolve_root()?;
        Ok(Self::from_root(root))
    }

    pub fn from_root(root: PathBuf) -> Self {
        Self {
            config_file: root.join("config.json"),
            catalog_cache_file: root.join("catalog-cache.json"),
            modules_dir: root.join("modules"),
            module_data_dir: root.join("module-data"),
            downloads_dir: root.join("downloads"),
            updates_dir: root.join("updates"),
            logs_dir: root.join("logs"),
            module_logs_dir: root.join("logs").join("modules"),
            guide_dir: root.join("guide"),
            root,
        }
    }

    pub fn ensure(&self) -> Result<()> {
        for dir in [
            &self.root,
            &self.modules_dir,
            &self.module_data_dir,
            &self.downloads_dir,
            &self.updates_dir,
            &self.logs_dir,
            &self.module_logs_dir,
            &self.guide_dir,
        ] {
            fs::create_dir_all(dir).with_context(|| format!("Не удалось создать каталог {}", dir.display()))?;
        }
        Ok(())
    }

    pub fn module_dir(&self, id: &str) -> PathBuf {
        self.modules_dir.join(id)
    }

    pub fn module_data_dir_for(&self, id: &str) -> PathBuf {
        self.module_data_dir.join(id)
    }

    pub fn module_log_file(&self, id: &str) -> PathBuf {
        self.module_logs_dir.join(format!("{id}.log"))
    }

    pub fn hub_log_file(&self) -> PathBuf {
        self.logs_dir.join("hub.log")
    }
}

fn resolve_root() -> Result<PathBuf> {
    if let Some(override_dir) = env::var_os("DOPE_HUB_DATA_DIR") {
        if !override_dir.is_empty() {
            return Ok(PathBuf::from(override_dir));
        }
    }

    // Portable mode: an empty `portable.flag` file next to DopeHub.exe stores
    // all data in a `data` folder beside the executable.
    if let Ok(exe) = env::current_exe() {
        if let Some(dir) = exe.parent() {
            if dir.join("portable.flag").exists() {
                return Ok(dir.join("data"));
            }
        }
    }

    if cfg!(windows) {
        if let Some(local) = env::var_os("LOCALAPPDATA") {
            return Ok(PathBuf::from(local).join("DopeHub"));
        }
    }
    if let Some(xdg) = env::var_os("XDG_DATA_HOME") {
        return Ok(PathBuf::from(xdg).join("DopeHub"));
    }
    if let Some(home) = env::var_os("HOME").or_else(|| env::var_os("USERPROFILE")) {
        return Ok(PathBuf::from(home).join(".local").join("share").join("DopeHub"));
    }
    Ok(env::current_dir().context("Не удалось определить каталог данных")?.join("DopeHubData"))
}

/// Atomically replace a small text/binary file.
pub fn atomic_write(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension(format!(
        "{}.tmp-{}",
        path.extension().and_then(|e| e.to_str()).unwrap_or("file"),
        std::process::id()
    ));
    fs::write(&tmp, bytes).with_context(|| format!("Не удалось записать {}", tmp.display()))?;
    if let Err(error) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(error).with_context(|| format!("Не удалось сохранить {}", path.display()));
    }
    Ok(())
}

pub fn unix_millis_now() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or_default()
}
