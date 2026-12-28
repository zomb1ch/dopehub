use std::collections::{BTreeMap, HashMap};
use std::env;
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{anyhow, bail, Context, Result};
use chrono::{DateTime, SecondsFormat, Utc};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};

use crate::events::EventSink;
use crate::models::{LifecycleAction, Manifest, RuntimeView, KIND_PROGRAM};

const NO_CONSOLE_WINDOW: u32 = 0x0800_0000;
static OP_COUNTER: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone)]
pub struct HookOutcome {
    pub stdout: String,
    pub stderr: String,
    pub exit_code: Option<i32>,
    pub timed_out: bool,
}

#[derive(Debug, Serialize, Deserialize)]
struct ElevatedRequest {
    program: String,
    args: Vec<String>,
    cwd: String,
    env: BTreeMap<String, String>,
    stdout: String,
    stderr: String,
    result: String,
}

#[derive(Debug, Serialize, Deserialize)]
struct ElevatedResult {
    exit_code: Option<i32>,
    error: Option<String>,
}

enum RunningProcess {
    Child { child: Child, pid: u32 },
    Elevated { handle: isize, pid: u32 },
}

impl Drop for RunningProcess {
    fn drop(&mut self) {
        if let RunningProcess::Elevated { handle, .. } = self {
            #[cfg(windows)]
            if *handle != 0 {
                unsafe {
                    windows_sys::Win32::Foundation::CloseHandle(*handle as _);
                }
            }
            *handle = 0;
        }
    }
}

struct RunningEntry {
    process: RunningProcess,
    started_at: DateTime<Utc>,
}

struct PreparedCommand {
    program: String,
    args: Vec<String>,
    env: BTreeMap<String, String>,
    elevation: String,
    timeout: Duration,
}

pub struct ModuleRunner {
    events: EventSink,
    running: Mutex<HashMap<String, RunningEntry>>,
    errors: Mutex<HashMap<String, String>>,
    hook_lock: Mutex<()>,
}

impl ModuleRunner {
    pub fn new(events: EventSink) -> Self {
        Self {
            events,
            running: Mutex::new(HashMap::new()),
            errors: Mutex::new(HashMap::new()),
            hook_lock: Mutex::new(()),
        }
    }

    pub fn last_error(&self, id: &str) -> Option<String> {
        self.errors.lock().get(id).cloned()
    }

    pub fn set_error(&self, id: &str, message: impl Into<String>) {
        self.errors.lock().insert(id.to_string(), message.into());
    }

    pub fn clear_error(&self, id: &str) {
        self.errors.lock().remove(id);
    }

    /// Checks whether a launched process is still alive. Returns true when an
    /// entry was removed (process ended).
    fn prune_one(entry: &mut RunningEntry) -> bool {
        match &mut entry.process {
            RunningProcess::Child { child, .. } => match child.try_wait() {
                Ok(Some(_)) => true,
                Err(_) => true,
                Ok(None) => false,
            },
            RunningProcess::Elevated { handle, .. } => {
                #[cfg(windows)]
                {
                    use windows_sys::Win32::Foundation::CloseHandle;
                    use windows_sys::Win32::System::Threading::WaitForSingleObject;
                    let wait = unsafe { WaitForSingleObject(*handle as _, 0) };
                    if wait == 0 {
                        unsafe {
                            CloseHandle(*handle as _);
                        }
                        *handle = 0;
                        true
                    } else {
                        false
                    }
                }
                #[cfg(not(windows))]
                {
                    let _ = handle;
                    true
                }
            }
        }
    }

    fn prune(&self, emit: bool) -> bool {
        let mut finished = false;
        {
            let mut running = self.running.lock();
            let ids: Vec<String> = running.keys().cloned().collect();
            for id in ids {
                let ended = running.get_mut(&id).map(Self::prune_one).unwrap_or(false);
                if ended {
                    running.remove(&id);
                    finished = true;
                }
            }
        }
        if finished && emit {
            self.events.refresh();
        }
        finished
    }

    pub fn runtime_info(&self, id: &str) -> RuntimeView {
        self.prune(false);
        let running = self.running.lock();
        match running.get(id) {
            Some(entry) => RuntimeView {
                process: "running".into(),
                pid: Some(match &entry.process {
                    RunningProcess::Child { pid, .. } => *pid,
                    RunningProcess::Elevated { pid, .. } => *pid,
                }),
                started_at: Some(entry.started_at.to_rfc3339_opts(SecondsFormat::Secs, true)),
            },
            None => RuntimeView { process: "stopped".into(), pid: None, started_at: None },
        }
    }

    pub fn reap_finished(&self) {
        self.prune(true);
    }

    fn prepare(&self, manifest: &Manifest, action: LifecycleAction, module_dir: &Path, data_dir: &Path) -> Result<PreparedCommand> {
        let spec = manifest
            .spec_for(action)
            .ok_or_else(|| anyhow!("В манифесте модуля нет команды «{}»", action.key()))?;
        let program = resolve_program(&spec.command, module_dir)?;
        let module_dir_text = module_dir.to_string_lossy().to_string();
        let data_dir_text = data_dir.to_string_lossy().to_string();
        let args = spec
            .args
            .iter()
            .map(|arg| substitute_placeholders(arg, &module_dir_text, &data_dir_text))
            .collect::<Vec<_>>();
        let mut env_map = BTreeMap::new();
        for (key, value) in &spec.env {
            env_map.insert(key.clone(), substitute_placeholders(value, &module_dir_text, &data_dir_text));
        }
        env_map.insert("DOPE_HUB_MODULE_ID".into(), manifest.id.clone());
        env_map.insert("DOPE_HUB_MODULE_DIR".into(), module_dir_text);
        env_map.insert("DOPE_HUB_DATA_DIR".into(), data_dir_text);
        env_map.insert("DOPE_HUB_VERSION".into(), env!("CARGO_PKG_VERSION").into());
        let elevation = manifest.effective_elevation(spec).to_string();
        let timeout = Duration::from_millis(spec.timeout_ms.unwrap_or_else(|| manifest.timeout()));
        Ok(PreparedCommand { program, args, env: env_map, elevation, timeout })
    }

    pub fn launch_program(&self, manifest: &Manifest, module_dir: &Path, data_dir: &Path, log_path: &Path) -> Result<String> {
        if manifest.kind != KIND_PROGRAM {
            bail!("Запускать как программу можно только модуль вида program");
        }
        self.prune(false);
        if self.running.lock().contains_key(&manifest.id) {
            return Ok("Программа уже запущена".into());
        }
        let prepared = self.prepare(manifest, LifecycleAction::Run, module_dir, data_dir)?;
        fs::create_dir_all(data_dir).ok();
        if let Some(parent) = log_path.parent() {
            fs::create_dir_all(parent).ok();
        }
        append_log(log_path, &format!("[launch] {} {:?} (elevation={})", prepared.program, prepared.args, prepared.elevation));
        if prepared.elevation == "admin" {
            let invocation = start_elevated(&prepared, module_dir)?;
            let pid = invocation.pid;
            self.running.lock().insert(
                manifest.id.clone(),
                RunningEntry {
                    process: RunningProcess::Elevated { handle: invocation.handle, pid },
                    started_at: Utc::now(),
                },
            );
            self.events.refresh();
            return Ok(format!("Программа запущена с правами администратора (PID {pid})"));
        }

        let log_file = OpenOptions::new().create(true).append(true).open(log_path).ok();
        let mut command = Command::new(&prepared.program);
        command
            .args(&prepared.args)
            .current_dir(module_dir)
            .envs(&prepared.env)
            .stdin(Stdio::null());
        if let Some(file) = log_file.as_ref() {
            if let Ok(clone) = file.try_clone() {
                command.stdout(Stdio::from(clone));
            }
            if let Ok(clone) = file.try_clone() {
                command.stderr(Stdio::from(clone));
            }
        } else {
            command.stdout(Stdio::null()).stderr(Stdio::null());
        }
        apply_creation_flags(&mut command);
        let child = command.spawn().map_err(|error| {
            anyhow!(
                "Не удалось запустить программу модуля «{}» (команда `{}`): {error}",
                manifest.name,
                prepared.program
            )
        })?;
        let pid = child.id();
        append_log(log_path, &format!("[launch] процесс запущен, PID {pid}"));
        self.running.lock().insert(
            manifest.id.clone(),
            RunningEntry { process: RunningProcess::Child { child, pid }, started_at: Utc::now() },
        );
        self.events.refresh();
        Ok(format!("Программа запущена (PID {pid})"))
    }

    pub fn stop_program(&self, id: &str) -> Result<bool> {
        let entry = self.running.lock().remove(id);
        let Some(mut entry) = entry else { return Ok(false) };
        kill_running(&mut entry, id);
        self.prune(false);
        self.events.refresh();
        Ok(true)
    }

    /// Runs a lifecycle hook. Non-elevated commands run with file-backed stdio;
    /// elevated commands are delegated to `DopeHub.exe --run-elevated` via UAC.
    pub fn run_hook(
        &self,
        manifest: &Manifest,
        action: LifecycleAction,
        module_dir: &Path,
        data_dir: &Path,
        log_path: &Path,
    ) -> Result<String> {
        let _guard = self.hook_lock.lock();
        let prepared = self.prepare(manifest, action, module_dir, data_dir)?;
        if let Some(parent) = log_path.parent() {
            fs::create_dir_all(parent).ok();
        }
        fs::create_dir_all(data_dir).ok();
        append_log(
            log_path,
            &format!(
                "[{}] {} {:?} (elevation={})",
                action.key(),
                prepared.program,
                prepared.args,
                prepared.elevation
            ),
        );
        let outcome = if prepared.elevation == "admin" {
            run_elevated_hook(&prepared, module_dir, &manifest.id, action)?
        } else {
            run_local_hook(&prepared, module_dir, &manifest.id, action)?
        };
        append_log(log_path, &format!("[{}] exit={:?} timed_out={}", action.key(), outcome.exit_code, outcome.timed_out));
        if !outcome.stdout.trim().is_empty() {
            append_log(log_path, &format!("[stdout]\n{}", outcome.stdout.trim_end()));
        }
        if !outcome.stderr.trim().is_empty() {
            append_log(log_path, &format!("[stderr]\n{}", outcome.stderr.trim_end()));
        }
        if outcome.timed_out {
            bail!(
                "Команда «{}» не завершилась за {:.0} с. {}",
                action.key(),
                prepared.timeout.as_secs_f64(),
                output_tail(&outcome)
            );
        }
        if outcome.exit_code != Some(0) {
            bail!(
                "Команда «{}» завершилась с кодом {}. {}",
                action.key(),
                outcome.exit_code.map(|c| c.to_string()).unwrap_or_else(|| "?".into()),
                output_tail(&outcome)
            );
        }
        Ok(last_output_line(&outcome))
    }

    /// Closing the hub detaches launched programs: they are external apps and
    /// keep running. We only close our handles. Lifecycle hooks are synchronous.
    pub fn shutdown(&self) {
        // Dropping entries closes our handles without terminating external apps.
        self.running.lock().clear();
    }
}

fn substitute_placeholders(value: &str, module_dir: &str, data_dir: &str) -> String {
    value.replace("{moduleDir}", module_dir).replace("{dataDir}", data_dir)
}

fn apply_creation_flags(command: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(NO_CONSOLE_WINDOW);
    }
    #[cfg(not(windows))]
    {
        let _ = command;
    }
}

fn resolve_program(command: &str, module_dir: &Path) -> Result<String> {
    let command = command.trim();
    let looks_like_path = command.contains('/') || command.contains('\\') || command.starts_with('.');
    if !looks_like_path {
        return Ok(command.to_string());
    }
    let canonical_root = fs::canonicalize(module_dir).with_context(|| format!("Каталог модуля недоступен: {}", module_dir.display()))?;
    let candidate = module_dir.join(command);
    let canonical = fs::canonicalize(&candidate).with_context(|| format!("Команда не найдена внутри модуля: {}", candidate.display()))?;
    if !canonical.starts_with(&canonical_root) {
        bail!("Команда выходит за пределы каталога модуля: {command}");
    }
    if !canonical.is_file() {
        bail!("Команда не является файлом: {command}");
    }
    Ok(canonical.to_string_lossy().to_string())
}

fn op_dir() -> Result<PathBuf> {
    let dir = env::temp_dir().join("DopeHub").join("ops");
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

fn op_files(id: &str, action: LifecycleAction) -> Result<(PathBuf, PathBuf, PathBuf, PathBuf, PathBuf)> {
    let dir = op_dir()?;
    let nonce = format!("{}-{}-{}", std::process::id(), OP_COUNTER.fetch_add(1, Ordering::SeqCst), Utc::now().timestamp_millis());
    let base = format!("{id}-{}-{nonce}", action.key());
    let stdout = dir.join(format!("{base}.out.log"));
    let stderr = dir.join(format!("{base}.err.log"));
    let request = dir.join(format!("{base}.request.json"));
    let result = dir.join(format!("{base}.result.json"));
    Ok((stdout, stderr, request, result, dir))
}

fn run_local_hook(prepared: &PreparedCommand, module_dir: &Path, id: &str, action: LifecycleAction) -> Result<HookOutcome> {
    let (stdout_path, stderr_path, _request, _result, _dir) = op_files(id, action)?;
    let stdout_file = File::create(&stdout_path)?;
    let stderr_file = File::create(&stderr_path)?;
    let mut command = Command::new(&prepared.program);
    command
        .args(&prepared.args)
        .current_dir(module_dir)
        .envs(&prepared.env)
        .stdin(Stdio::null())
        .stdout(Stdio::from(stdout_file))
        .stderr(Stdio::from(stderr_file));
    apply_creation_flags(&mut command);
    let mut child = command.spawn().map_err(|error| anyhow!("Не удалось запустить команду `{}`: {error}", prepared.program))?;
    let started = Instant::now();
    let mut timed_out = false;
    let exit_code = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status.code(),
            Ok(None) => {
                if started.elapsed() >= prepared.timeout {
                    timed_out = true;
                    let _ = child.kill();
                    let _ = child.wait();
                    break None;
                }
                thread::sleep(Duration::from_millis(35));
            }
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = fs::remove_file(&stdout_path);
                let _ = fs::remove_file(&stderr_path);
                return Err(anyhow!("Ошибка ожидания команды `{}`: {error}", prepared.program));
            }
        }
    };
    let stdout = fs::read_to_string(&stdout_path).unwrap_or_default();
    let stderr = fs::read_to_string(&stderr_path).unwrap_or_default();
    let _ = fs::remove_file(&stdout_path);
    let _ = fs::remove_file(&stderr_path);
    Ok(HookOutcome { stdout, stderr, exit_code, timed_out })
}

fn output_tail(outcome: &HookOutcome) -> String {
    let mut text = String::new();
    if !outcome.stderr.trim().is_empty() {
        text.push_str(outcome.stderr.trim());
    } else if !outcome.stdout.trim().is_empty() {
        text.push_str(outcome.stdout.trim());
    }
    if text.chars().count() > 700 {
        let skip = text.chars().count() - 700;
        text = text.chars().skip(skip).collect::<String>();
        text.insert_str(0, "…");
    }
    text.replace(['\r', '\n'], " ")
}

fn last_output_line(outcome: &HookOutcome) -> String {
    let source = if !outcome.stdout.trim().is_empty() { &outcome.stdout } else { &outcome.stderr };
    source
        .lines()
        .rev()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .map(|line| {
            if line.chars().count() > 240 {
                let mut clipped: String = line.chars().take(239).collect();
                clipped.push('…');
                clipped
            } else {
                line.to_string()
            }
        })
        .unwrap_or_default()
}

fn append_log(path: &Path, text: &str) {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if fs::metadata(path).map(|m| m.len() > 2 * 1024 * 1024).unwrap_or(false) {
        let _ = fs::remove_file(path);
    }
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let timestamp = Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true);
        for line in text.lines() {
            let _ = writeln!(file, "[{timestamp}] {line}");
        }
    }
}

fn kill_running(entry: &mut RunningEntry, id: &str) {
    let pid = match &entry.process {
        RunningProcess::Child { pid, .. } | RunningProcess::Elevated { pid, .. } => *pid,
    };
    #[cfg(windows)]
    {
        if pid != 0 {
            let mut command = Command::new("taskkill");
            command.args(["/PID", &pid.to_string(), "/T", "/F"]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
            apply_creation_flags(&mut command);
            let _ = command.status();
        }
    }
    match &mut entry.process {
        RunningProcess::Child { child, .. } => {
            let _ = child.kill();
            let _ = child.wait();
        }
        RunningProcess::Elevated { handle, .. } => {
            #[cfg(windows)]
            unsafe {
                use windows_sys::Win32::System::Threading::TerminateProcess;
                let _ = TerminateProcess(*handle as _, 1);
                windows_sys::Win32::Foundation::CloseHandle(*handle as _);
            }
            #[cfg(not(windows))]
            let _ = handle;
            *handle = 0;
        }
    }
    let _ = id;
}

// ---------------------------------------------------------------------------
// Elevated execution (UAC)
// ---------------------------------------------------------------------------

struct ElevatedInvocation {
    handle: isize,
    pid: u32,
}

#[cfg(windows)]
fn shell_execute_elevated(exe: &Path, params: &str, cwd: &Path) -> Result<ElevatedInvocation> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE};
    use windows_sys::Win32::System::Threading::GetProcessId;
    use windows_sys::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SEE_MASK_NO_CONSOLE, SHELLEXECUTEINFOW};
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_HIDE;

    fn wide(text: &str) -> Vec<u16> {
        std::ffi::OsStr::new(text).encode_wide().chain(std::iter::once(0)).collect()
    }
    let verb = wide("runas");
    let file = wide(&exe.to_string_lossy());
    let parameters = wide(params);
    let directory = wide(&cwd.to_string_lossy());
    unsafe {
        let com_init = CoInitializeEx(std::ptr::null_mut(), (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32);
        let mut info: SHELLEXECUTEINFOW = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
        info.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NO_CONSOLE;
        info.lpVerb = verb.as_ptr();
        info.lpFile = file.as_ptr();
        info.lpParameters = parameters.as_ptr();
        info.lpDirectory = directory.as_ptr();
        info.nShow = SW_HIDE as i32;
        let ok = ShellExecuteExW(&mut info);
        let error = if ok == 0 { Some(std::io::Error::last_os_error()) } else { None };
        if com_init >= 0 {
            CoUninitialize();
        }
        if let Some(error) = error {
            if error.raw_os_error() == Some(1223) {
                bail!("Запрос прав администратора отменён пользователем.");
            }
            bail!("Не удалось запустить команду с правами администратора: {error}");
        }
        if info.hProcess.is_null() {
            bail!("Windows не вернул дескриптор процесса, запущенного с правами администратора.");
        }
        let pid = GetProcessId(info.hProcess);
        let handle = info.hProcess as isize;
        Ok(ElevatedInvocation { handle, pid })
    }
}

#[cfg(windows)]
fn wait_handle(handle: isize, timeout_ms: Option<u64>) -> bool {
    use windows_sys::Win32::Foundation::WAIT_TIMEOUT;
    use windows_sys::Win32::System::Threading::WaitForSingleObject;
    let timeout = timeout_ms.map(|ms| ms.min(u32::MAX as u64) as u32).unwrap_or(0xFFFF_FFFF);
    let result = unsafe { WaitForSingleObject(handle as _, timeout) };
    result != WAIT_TIMEOUT
}

#[cfg(windows)]
fn run_elevated_hook(prepared: &PreparedCommand, module_dir: &Path, id: &str, action: LifecycleAction) -> Result<HookOutcome> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::TerminateProcess;
    let (stdout_path, stderr_path, request_path, result_path, _dir) = op_files(id, action)?;
    let request = ElevatedRequest {
        program: prepared.program.clone(),
        args: prepared.args.clone(),
        cwd: module_dir.to_string_lossy().to_string(),
        env: prepared.env.clone(),
        stdout: stdout_path.to_string_lossy().to_string(),
        stderr: stderr_path.to_string_lossy().to_string(),
        result: result_path.to_string_lossy().to_string(),
    };
    fs::write(&request_path, serde_json::to_vec(&request)?)?;
    let exe = env::current_exe().context("Не удалось определить путь к DopeHub.exe")?;
    let params = format!("--run-elevated \"{}\"", request_path.display());
    let inv = shell_execute_elevated(&exe, &params, module_dir)?;
    let mut timed_out = false;
    let wait = wait_handle(inv.handle, Some(prepared.timeout.as_millis() as u64));
    if !wait {
        timed_out = true;
        unsafe {
            TerminateProcess(inv.handle as _, 1);
            wait_handle(inv.handle, Some(3000));
            CloseHandle(inv.handle as _);
        }
    } else {
        unsafe {
            CloseHandle(inv.handle as _);
        }
    }
    let stdout = fs::read_to_string(&stdout_path).unwrap_or_default();
    let stderr = fs::read_to_string(&stderr_path).unwrap_or_default();
    let response: Option<ElevatedResult> = fs::read(&result_path).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok());
    for path in [&stdout_path, &stderr_path, &request_path, &result_path] {
        let _ = fs::remove_file(path);
    }
    if timed_out {
        return Ok(HookOutcome { stdout, stderr, exit_code: None, timed_out: true });
    }
    let Some(response) = response else {
        bail!("Команда с правами администратора не вернула результат. {}", output_tail(&HookOutcome { stdout, stderr, exit_code: None, timed_out: false }));
    };
    if let Some(error) = response.error {
        bail!("{error}");
    }
    Ok(HookOutcome { stdout, stderr, exit_code: response.exit_code, timed_out: false })
}

#[cfg(windows)]
fn start_elevated(prepared: &PreparedCommand, module_dir: &Path) -> Result<ElevatedInvocation> {
    let (stdout_path, stderr_path, request_path, result_path, _dir) = op_files(&prepared.env.get("DOPE_HUB_MODULE_ID").cloned().unwrap_or_default(), LifecycleAction::Run)?;
    let request = ElevatedRequest {
        program: prepared.program.clone(),
        args: prepared.args.clone(),
        cwd: module_dir.to_string_lossy().to_string(),
        env: prepared.env.clone(),
        stdout: stdout_path.to_string_lossy().to_string(),
        stderr: stderr_path.to_string_lossy().to_string(),
        result: result_path.to_string_lossy().to_string(),
    };
    fs::write(&request_path, serde_json::to_vec(&request)?)?;
    let exe = env::current_exe().context("Не удалось определить путь к DopeHub.exe")?;
    let params = format!("--run-elevated \"{}\"", request_path.display());
    shell_execute_elevated(&exe, &params, module_dir)
}

#[cfg(not(windows))]
fn run_elevated_hook(_prepared: &PreparedCommand, _module_dir: &Path, _id: &str, _action: LifecycleAction) -> Result<HookOutcome> {
    bail!("Запуск с правами администратора поддерживается только в Windows");
}

#[cfg(not(windows))]
fn start_elevated(_prepared: &PreparedCommand, _module_dir: &Path) -> Result<ElevatedInvocation> {
    bail!("Запуск с правами администратора поддерживается только в Windows");
}

/// Entry point for `DopeHub.exe --run-elevated <request.json>`. This helper
/// runs with the administrator token obtained through UAC, starts the module
/// hook synchronously, redirects its output to files and writes the exit code
/// for the unelevated parent process.
pub fn run_elevated_helper(request_path: &Path) -> i32 {
    let result = (|| -> Result<()> {
        let request: ElevatedRequest = serde_json::from_slice(&fs::read(request_path).context("Не удалось прочитать запрос elevated-режима")?)
            .context("Некорректный запрос elevated-режима")?;
        let write_result = |payload: &ElevatedResult| {
            let _ = fs::write(&request.result, serde_json::to_vec(payload).unwrap_or_default());
        };
        let stdout = File::create(&request.stdout).context("Не удалось создать файл stdout")?;
        let stderr = File::create(&request.stderr).context("Не удалось создать файл stderr")?;
        let mut command = Command::new(&request.program);
        command
            .args(&request.args)
            .current_dir(&request.cwd)
            .envs(&request.env)
            .stdin(Stdio::null())
            .stdout(Stdio::from(stdout))
            .stderr(Stdio::from(stderr));
        apply_creation_flags(&mut command);
        let mut child = match command.spawn() {
            Ok(child) => child,
            Err(error) => {
                write_result(&ElevatedResult { exit_code: None, error: Some(format!("Не удалось запустить `{}`: {error}", request.program)) });
                let _ = fs::remove_file(request_path);
                return Ok(());
            }
        };
        let status = child.wait();
        let payload = match status {
            Ok(status) => ElevatedResult { exit_code: status.code(), error: None },
            Err(error) => ElevatedResult { exit_code: None, error: Some(format!("Ошибка ожидания процесса: {error}")) },
        };
        write_result(&payload);
        let _ = fs::remove_file(request_path);
        Ok(())
    })();
    match result {
        Ok(()) => 0,
        Err(error) => {
            let fallback = ElevatedResult { exit_code: None, error: Some(format!("{error:#}")) };
            if let Ok(request) = fs::read_to_string(request_path).map(|text| serde_json::from_str::<ElevatedRequest>(&text)) {
                if let Ok(request) = request {
                    let _ = fs::write(&request.result, serde_json::to_vec(&fallback).unwrap_or_default());
                }
            }
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn elevated_helper_runs_command_and_writes_result() {
        let dir = tempfile::tempdir().unwrap();
        let stdout = dir.path().join("out.log");
        let stderr = dir.path().join("err.log");
        let result = dir.path().join("result.json");
        let request_path = dir.path().join("request.json");
        let request = ElevatedRequest {
            program: "node".into(),
            args: vec!["-e".into(), "console.log('helper-ok'); console.error('helper-err')".into()],
            cwd: dir.path().to_string_lossy().to_string(),
            env: BTreeMap::new(),
            stdout: stdout.to_string_lossy().to_string(),
            stderr: stderr.to_string_lossy().to_string(),
            result: result.to_string_lossy().to_string(),
        };
        fs::write(&request_path, serde_json::to_vec(&request).unwrap()).unwrap();
        assert_eq!(run_elevated_helper(&request_path), 0);
        let parsed: ElevatedResult = serde_json::from_slice(&fs::read(&result).unwrap()).unwrap();
        assert_eq!(parsed.exit_code, Some(0));
        assert!(parsed.error.is_none());
        assert!(fs::read_to_string(&stdout).unwrap().contains("helper-ok"));
        assert!(fs::read_to_string(&stderr).unwrap().contains("helper-err"));
        assert!(!request_path.exists());
    }

    #[test]
    fn elevated_helper_reports_nonzero_exit_and_spawn_errors() {
        let dir = tempfile::tempdir().unwrap();
        let build = |program: &str, args: Vec<String>| {
            let stdout = dir.path().join("out.log");
            let stderr = dir.path().join("err.log");
            let result = dir.path().join("result.json");
            let request_path = dir.path().join("request.json");
            let request = ElevatedRequest {
                program: program.into(),
                args,
                cwd: dir.path().to_string_lossy().to_string(),
                env: BTreeMap::new(),
                stdout: stdout.to_string_lossy().to_string(),
                stderr: stderr.to_string_lossy().to_string(),
                result: result.to_string_lossy().to_string(),
            };
            fs::write(&request_path, serde_json::to_vec(&request).unwrap()).unwrap();
            run_elevated_helper(&request_path);
            let parsed: ElevatedResult = serde_json::from_slice(&fs::read(&result).unwrap()).unwrap();
            parsed
        };
        let failed = build("node", vec!["-e".into(), "process.exit(7)".into()]);
        assert_eq!(failed.exit_code, Some(7));
        let missing = build("definitely-not-installed-program-xyz", vec![]);
        assert!(missing.error.unwrap_or_default().contains("Не удалось запустить"));
    }
}
