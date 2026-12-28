use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, SyncSender};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{anyhow, bail, Context, Result};
use chrono::{DateTime, SecondsFormat, Utc};
use parking_lot::Mutex;
use serde_json::{json, Value};

use crate::events::{EventSink, UiEvent};
use crate::models::{Manifest, RuntimeView};

const MAX_LOG_BYTES: u64 = 2 * 1024 * 1024;
const NO_CONSOLE_WINDOW: u32 = 0x0800_0000;

struct LogSink {
    file: Mutex<File>,
}

impl LogSink {
    fn open(path: &Path) -> Result<Arc<Self>> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        if fs::metadata(path).map(|m| m.len() > MAX_LOG_BYTES).unwrap_or(false) {
            let _ = fs::remove_file(path);
        }
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .with_context(|| format!("Не удалось открыть журнал {}", path.display()))?;
        Ok(Arc::new(Self { file: Mutex::new(file) }))
    }

    fn line(&self, text: &str) {
        let mut file = self.file.lock();
        let timestamp = Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true);
        let _ = writeln!(file, "[{timestamp}] {text}");
    }
}

struct ProcessShared {
    alive: AtomicBool,
    stopping: AtomicBool,
    stdin: Mutex<Option<ChildStdin>>,
    pending: Mutex<HashMap<u64, SyncSender<std::result::Result<Value, String>>>>,
    next_id: AtomicU64,
    last_used: Mutex<Instant>,
    last_error: Mutex<Option<String>>,
    last_stderr: Mutex<String>,
}

impl ProcessShared {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            alive: AtomicBool::new(true),
            stopping: AtomicBool::new(false),
            stdin: Mutex::new(None),
            pending: Mutex::new(HashMap::new()),
            next_id: AtomicU64::new(1),
            last_used: Mutex::new(Instant::now()),
            last_error: Mutex::new(None),
            last_stderr: Mutex::new(String::new()),
        })
    }

    fn fail_pending(&self, message: &str) {
        let pending: Vec<_> = self.pending.lock().drain().map(|(_, tx)| tx).collect();
        for sender in pending {
            let _ = sender.send(Err(message.to_string()));
        }
    }

    fn touch(&self) {
        *self.last_used.lock() = Instant::now();
    }

    fn has_pending(&self) -> bool {
        !self.pending.lock().is_empty()
    }

    fn error_text(&self) -> Option<String> {
        self.last_error.lock().clone()
    }
}

pub struct RunningProcess {
    shared: Arc<ProcessShared>,
    child: Mutex<Option<Child>>,
    manifest: Manifest,
    started_at: DateTime<Utc>,
}

impl RunningProcess {
    fn spawn(
        manifest: &Manifest,
        module_dir: &Path,
        data_dir: &Path,
        log_path: &Path,
        module_id: &str,
        events: &EventSink,
    ) -> Result<Arc<Self>> {
        fs::create_dir_all(data_dir).with_context(|| format!("Не удалось создать каталог данных {}", data_dir.display()))?;
        let program = resolve_program(&manifest.runtime.command, module_dir)?;
        let logs = LogSink::open(log_path)?;
        logs.line(&format!(
            "--- запуск {} v{} (pid будет указан системой) ---",
            manifest.id, manifest.version
        ));
        let mut command = Command::new(&program);
        command
            .args(&manifest.runtime.args)
            .current_dir(module_dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        for (key, value) in &manifest.runtime.env {
            command.env(key, value);
        }
        command
            .env("DOPE_HUB_MODULE_ID", &manifest.id)
            .env("DOPE_HUB_DATA_DIR", data_dir)
            .env("DOPE_HUB_VERSION", env!("CARGO_PKG_VERSION"));
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(NO_CONSOLE_WINDOW);
        }
        let mut child = command.spawn().map_err(|error| {
            anyhow!(
                "Не удалось запустить процесс модуля «{}» (команда `{}`): {error}. Убедитесь, что программа установлена и доступна в PATH.",
                manifest.name,
                manifest.runtime.command
            )
        })?;
        let pid = child.id();
        logs.line(&format!("процесс запущен, pid={pid}, команда={} {:?}", manifest.runtime.command, manifest.runtime.args));
        let stdin = child.stdin.take().ok_or_else(|| anyhow!("Не удалось открыть stdin модуля"))?;
        let stdout = child.stdout.take().ok_or_else(|| anyhow!("Не удалось открыть stdout модуля"))?;
        let stderr = child.stderr.take().ok_or_else(|| anyhow!("Не удалось открыть stderr модуля"))?;

        let shared = ProcessShared::new();
        *shared.stdin.lock() = Some(stdin);
        let process = Arc::new(Self {
            shared: shared.clone(),
            child: Mutex::new(Some(child)),
            manifest: manifest.clone(),
            started_at: Utc::now(),
        });

        // stdout: JSON-RPC responses and module events.
        {
            let shared = shared.clone();
            let logs = logs.clone();
            let events = events.clone();
            let module_id = module_id.to_string();
            let module_name = manifest.name.clone();
            thread::Builder::new()
                .name(format!("module-out-{module_id}"))
                .spawn(move || {
                    let reader = BufReader::new(stdout);
                    for line in reader.lines() {
                        let Ok(line) = line else { break };
                        let trimmed = line.trim();
                        if trimmed.is_empty() {
                            continue;
                        }
                        let parsed: Option<Value> = serde_json::from_str(trimmed).ok();
                        let Some(value) = parsed else {
                            logs.line(&format!("[stdout] {trimmed}"));
                            continue;
                        };
                        if let Some(id) = value.get("id").and_then(Value::as_u64) {
                            let sender = shared.pending.lock().remove(&id);
                            if let Some(sender) = sender {
                                let outcome = if let Some(error) = value.get("error") {
                                    let message = error
                                        .get("message")
                                        .and_then(Value::as_str)
                                        .unwrap_or("Модуль вернул ошибку");
                                    Err(message.to_string())
                                } else {
                                    Ok(value.get("result").cloned().unwrap_or(Value::Null))
                                };
                                let _ = sender.send(outcome);
                            } else {
                                logs.line(&format!("[protocol] ответ на неизвестный/просроченный запрос id={id}"));
                            }
                            continue;
                        }
                        if value.get("method").and_then(Value::as_str) == Some("event") {
                            let params = value.get("params").cloned().unwrap_or(Value::Null);
                            match params.get("type").and_then(Value::as_str) {
                                Some("toast") => {
                                    let title = truncate_chars(params.get("title").and_then(Value::as_str).unwrap_or("Модуль"), 100);
                                    let body = truncate_chars(params.get("body").and_then(Value::as_str).unwrap_or(""), 400);
                                    let level = match params.get("level").and_then(Value::as_str) {
                                        Some("success") => "success",
                                        Some("warning") => "warning",
                                        Some("error") => "error",
                                        _ => "info",
                                    };
                                    events.toast(level, format!("{module_name}: {title}"), body);
                                }
                                Some("panelInvalidate") => events.invalidate_panel(&module_id),
                                _ => logs.line(&format!("[protocol] неизвестное событие: {params}")),
                            }
                            continue;
                        }
                        logs.line(&format!("[protocol] нераспознанное сообщение модуля: {trimmed}"));
                    }
                    finish_process(&shared, &logs, &events, &module_id, &module_name);
                })
                .ok();
        }

        // stderr: diagnostic logs for module developers.
        {
            let shared = shared.clone();
            let logs = logs.clone();
            thread::Builder::new()
                .name(format!("module-err-{module_id}"))
                .spawn(move || {
                    let reader = BufReader::new(stderr);
                    for line in reader.lines().map_while(std::result::Result::ok) {
                        let trimmed = line.trim();
                        if trimmed.is_empty() {
                            continue;
                        }
                        logs.line(&format!("[stderr] {trimmed}"));
                        *shared.last_stderr.lock() = truncate_chars(trimmed, 240);
                    }
                })
                .ok();
        }

        Ok(process)
    }

    fn request(&self, method: &str, params: Value, timeout: Duration) -> Result<Value> {
        if !self.shared.alive.load(Ordering::SeqCst) {
            bail!(
                "{}",
                self.shared
                    .error_text()
                    .unwrap_or_else(|| "Процесс модуля не запущен".to_string())
            );
        }
        let id = self.shared.next_id.fetch_add(1, Ordering::SeqCst);
        let (sender, receiver) = mpsc::sync_channel(1);
        self.shared.pending.lock().insert(id, sender);
        let line = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params,
        })
        .to_string();
        let write_result = {
            let mut guard = self.shared.stdin.lock();
            match guard.as_mut() {
                Some(stdin) => writeln!(stdin, "{line}")
                    .and_then(|_| stdin.flush())
                    .map_err(|error| error.to_string()),
                None => Err("канал ввода модуля закрыт".to_string()),
            }
        };
        if let Err(error) = write_result {
            self.shared.pending.lock().remove(&id);
            let message = format!("Не удалось отправить запрос модулю «{}»: {error}", self.manifest.name);
            *self.shared.last_error.lock() = Some(message.clone());
            self.shared.alive.store(false, Ordering::SeqCst);
            bail!(message);
        }
        match receiver.recv_timeout(timeout) {
            Ok(Ok(value)) => {
                self.shared.touch();
                Ok(value)
            }
            Ok(Err(message)) => Err(anyhow!(message)),
            Err(RecvTimeoutError::Timeout) => {
                self.shared.pending.lock().remove(&id);
                bail!(
                    "Модуль «{}» не ответил на запрос «{method}» за {:.1} с",
                    self.manifest.name,
                    timeout.as_secs_f32()
                )
            }
            Err(RecvTimeoutError::Disconnected) => Err(anyhow!("Процесс модуля «{}» завершился", self.manifest.name)),
        }
    }

    pub fn call(&self, operation: &str, params: Value, timeout: Duration) -> Result<Value> {
        self.request("call", json!({ "method": operation, "params": params }), timeout)
    }

    pub fn notify(&self, method: &str, params: Value) {
        if !self.shared.alive.load(Ordering::SeqCst) {
            return;
        }
        let line = json!({ "jsonrpc": "2.0", "method": method, "params": params }).to_string();
        let mut guard = self.shared.stdin.lock();
        if let Some(stdin) = guard.as_mut() {
            let _ = writeln!(stdin, "{line}").and_then(|_| stdin.flush());
        }
    }

    fn shutdown(&self) {
        self.shared.stopping.store(true, Ordering::SeqCst);
        let _ = self.request("shutdown", json!({}), Duration::from_millis(350));
        self.shared.alive.store(false, Ordering::SeqCst);
        self.shared.fail_pending("Модуль остановлен");
        let deadline = Instant::now() + Duration::from_millis(700);
        let mut child_guard = self.child.lock();
        if let Some(child) = child_guard.as_mut() {
            loop {
                match child.try_wait() {
                    Ok(Some(_)) => break,
                    _ if Instant::now() >= deadline => {
                        let _ = child.kill();
                        let _ = child.wait();
                        break;
                    }
                    _ => thread::sleep(Duration::from_millis(25)),
                }
            }
        }
        *child_guard = None;
        self.shared.stdin.lock().take();
    }

    fn pid(&self) -> Option<u32> {
        self.child.lock().as_ref().map(Child::id)
    }
}

impl Drop for RunningProcess {
    fn drop(&mut self) {
        self.shared.stopping.store(true, Ordering::SeqCst);
        self.shared.alive.store(false, Ordering::SeqCst);
        self.shared.fail_pending("Модуль остановлен");
        self.shared.stdin.lock().take();
        if let Some(mut child) = self.child.lock().take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

fn finish_process(shared: &Arc<ProcessShared>, logs: &Arc<LogSink>, events: &EventSink, module_id: &str, module_name: &str) {
    let was_running = shared.alive.swap(false, Ordering::SeqCst);
    shared.stdin.lock().take();
    let stopping = shared.stopping.load(Ordering::SeqCst);
    if stopping {
        shared.fail_pending("Модуль остановлен");
        return;
    }
    let stderr = shared.last_stderr.lock().clone();
    let mut message = format!("Процесс модуля «{module_name}» завершился неожиданно.");
    if !stderr.is_empty() {
        message.push_str(&format!(" Последняя строка stderr: {stderr}"));
    }
    *shared.last_error.lock() = Some(message.clone());
    logs.line(&format!("аварийное завершение: {message}"));
    shared.fail_pending(&message);
    if was_running {
        let _ = module_id;
        events.refresh();
    }
}

fn truncate_chars(value: &str, max: usize) -> String {
    if value.chars().count() <= max {
        value.replace(['\r', '\n'], " ")
    } else {
        let mut clipped: String = value.chars().take(max.saturating_sub(1)).collect();
        clipped.push('…');
        clipped.replace(['\r', '\n'], " ")
    }
}

fn resolve_program(command: &str, module_dir: &Path) -> Result<std::path::PathBuf> {
    let looks_like_path = command.contains('/') || command.contains('\\') || command.starts_with('.');
    if !looks_like_path {
        return Ok(std::path::PathBuf::from(command));
    }
    let canonical_root = fs::canonicalize(module_dir)
        .with_context(|| format!("Каталог модуля недоступен: {}", module_dir.display()))?;
    let candidate = module_dir.join(command);
    let canonical = fs::canonicalize(&candidate)
        .with_context(|| format!("Команда запуска модуля не найдена: {}", candidate.display()))?;
    if !canonical.starts_with(&canonical_root) {
        bail!("Команда запуска модуля выходит за пределы его каталога: {command}");
    }
    if !canonical.is_file() {
        bail!("Команда запуска модуля не является файлом: {command}");
    }
    Ok(canonical)
}

pub struct RuntimeManager {
    inner: Mutex<HashMap<String, Arc<RunningProcess>>>,
    spawn_lock: Mutex<()>,
    events: EventSink,
}

impl RuntimeManager {
    pub fn new(events: EventSink) -> Self {
        Self { inner: Mutex::new(HashMap::new()), spawn_lock: Mutex::new(()), events }
    }

    pub fn info(&self, id: &str) -> RuntimeView {
        let process = self.inner.lock().get(id).cloned();
        match process {
            Some(process) if process.shared.alive.load(Ordering::SeqCst) => RuntimeView {
                process: "running".into(),
                pid: process.pid(),
                started_at: Some(process.started_at.to_rfc3339_opts(SecondsFormat::Secs, true)),
                last_error: None,
            },
            Some(process) => RuntimeView {
                process: "error".into(),
                pid: None,
                started_at: Some(process.started_at.to_rfc3339_opts(SecondsFormat::Secs, true)),
                last_error: Some(
                    process
                        .shared
                        .error_text()
                        .unwrap_or_else(|| "Процесс модуля завершился".into()),
                ),
            },
            None => RuntimeView { process: "stopped".into(), pid: None, started_at: None, last_error: None },
        }
    }

    pub fn start(
        &self,
        manifest: &Manifest,
        module_dir: &Path,
        settings: Value,
        data_dir: &Path,
        log_path: &Path,
    ) -> Result<Arc<RunningProcess>> {
        let _spawn_guard = self.spawn_lock.lock();
        if let Some(existing) = self.inner.lock().get(&manifest.id).cloned() {
            if existing.shared.alive.load(Ordering::SeqCst) {
                existing.shared.touch();
                return Ok(existing);
            }
            self.inner.lock().remove(&manifest.id);
            self.events.refresh();
        }

        let process = RunningProcess::spawn(manifest, module_dir, data_dir, log_path, &manifest.id, &self.events)?;
        self.inner.lock().insert(manifest.id.clone(), process.clone());
        let init_params = json!({
            "settings": settings,
            "module": {
                "id": manifest.id,
                "version": manifest.version,
                "dataDir": data_dir.to_string_lossy(),
            },
            "hubVersion": env!("CARGO_PKG_VERSION"),
        });
        let init_timeout = Duration::from_millis(manifest.timeout().max(15_000));
        match process.request("initialize", init_params, init_timeout) {
            Ok(_) => {
                self.events.refresh();
                Ok(process)
            }
            Err(error) => {
                self.inner.lock().remove(&manifest.id);
                process.shared.stopping.store(true, Ordering::SeqCst);
                process.shared.alive.store(false, Ordering::SeqCst);
                process.shared.fail_pending("Инициализация модуля не удалась");
                let mut child = process.child.lock();
                if let Some(child) = child.as_mut() {
                    let _ = child.kill();
                    let _ = child.wait();
                }
                *child = None;
                drop(child);
                drop(process);
                self.events.refresh();
                Err(anyhow!("Модуль «{}» не прошёл инициализацию: {error}", manifest.name))
            }
        }
    }

    pub fn call(
        &self,
        manifest: &Manifest,
        module_dir: &Path,
        settings: &Value,
        data_dir: &Path,
        log_path: &Path,
        operation: &str,
        params: Value,
        timeout: Duration,
    ) -> Result<Value> {
        let process = self.start(manifest, module_dir, settings.clone(), data_dir, log_path)?;
        process.call(operation, params, timeout)
    }

    pub fn notify_settings(&self, id: &str, settings: &Value) {
        if let Some(process) = self.inner.lock().get(id).cloned() {
            process.notify("settingsChanged", json!({ "settings": settings }));
        }
    }

    pub fn stop(&self, id: &str) -> bool {
        let process = self.inner.lock().remove(id);
        if let Some(process) = process {
            process.shutdown();
            self.events.refresh();
            true
        } else {
            false
        }
    }

    pub fn stop_all(&self) {
        let processes: Vec<Arc<RunningProcess>> = self.inner.lock().drain().map(|(_, p)| p).collect();
        for process in processes {
            process.shutdown();
        }
    }

    pub fn reap_idle(&self, idle: Duration) -> usize {
        if idle.is_zero() {
            return 0;
        }
        let now = Instant::now();
        let to_stop: Vec<String> = {
            let inner = self.inner.lock();
            inner
                .iter()
                .filter(|(_, process)| {
                    process.shared.alive.load(Ordering::SeqCst)
                        && !process.shared.has_pending()
                        && now.duration_since(*process.shared.last_used.lock()) >= idle
                })
                .map(|(id, _)| id.clone())
                .collect()
        };
        let mut count = 0;
        for id in to_stop {
            if self.stop(&id) {
                count += 1;
            }
        }
        count
    }
}

impl Drop for RuntimeManager {
    fn drop(&mut self) {
        self.stop_all();
    }
}

#[allow(dead_code)]
fn _assert_send_sync() {
    fn assert<T: Send + Sync>() {}
    assert::<RuntimeManager>();
    assert::<RunningProcess>();
    let _ = UiEvent::Refresh;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::parse_manifest;

    fn manifest_for_script(dir: &Path, script: &str) -> (Manifest, std::path::PathBuf) {
        fs::create_dir_all(dir.join("backend")).unwrap();
        fs::write(dir.join("backend").join("index.cjs"), script).unwrap();
        let raw = json!({
            "schemaVersion": 1,
            "id": "com.example.rpc",
            "name": "RPC Test",
            "version": "1.0.0",
            "runtime": { "command": "node", "args": ["backend/index.cjs"] },
            "timeoutMs": 4000
        });
        (parse_manifest(&raw.to_string()).unwrap(), dir.to_path_buf())
    }

    #[test]
    fn starts_module_calls_methods_and_stops() {
        let dir = tempfile::tempdir().unwrap();
        let (manifest, module_dir) = manifest_for_script(
            dir.path(),
            r#"
            const readline = require('node:readline');
            const rl = readline.createInterface({ input: process.stdin });
            function send(msg){ process.stdout.write(JSON.stringify(msg)+'\n'); }
            rl.on('line', (line) => {
              const req = JSON.parse(line);
              if (req.id === undefined) return;
              let result = null;
              if (req.method === 'initialize') result = { ready: true, settings: req.params.settings };
              if (req.method === 'ping') result = { pong: true };
              if (req.method === 'call') result = { echo: req.params };
              if (req.method === 'shutdown') { send({jsonrpc:'2.0', id:req.id, result:{ok:true}}); setTimeout(()=>process.exit(0),10); return; }
              send({ jsonrpc: '2.0', id: req.id, result });
            });
            "#,
        );
        let events = EventSink::new(|_| {});
        let runtime = RuntimeManager::new(events);
        let data = dir.path().join("data");
        let log = dir.path().join("module.log");
        let value = runtime
            .call(&manifest, &module_dir, &json!({"a": 1}), &data, &log, "getPanel", json!({"x": 2}), Duration::from_secs(4))
            .unwrap();
        assert_eq!(value["echo"]["method"], "getPanel");
        assert_eq!(value["echo"]["params"]["x"], 2);
        assert_eq!(runtime.info("com.example.rpc").process, "running");
        assert!(runtime.stop("com.example.rpc"));
        assert_eq!(runtime.info("com.example.rpc").process, "stopped");
    }

    #[test]
    fn reports_timeout_and_missing_program() {
        let dir = tempfile::tempdir().unwrap();
        let (manifest, module_dir) = manifest_for_script(
            dir.path(),
            r#"
            const readline = require('node:readline');
            const rl = readline.createInterface({ input: process.stdin });
            rl.on('line', (line) => {
              const req = JSON.parse(line);
              if (req.id === undefined) return;
              if (req.method === 'initialize') process.stdout.write(JSON.stringify({jsonrpc:'2.0',id:req.id,result:{ok:true}})+'\n');
              // Never answer calls.
            });
            "#,
        );
        let runtime = RuntimeManager::new(EventSink::new(|_| {}));
        let error = runtime
            .call(&manifest, &module_dir, &json!({}), &dir.path().join("data"), &dir.path().join("m.log"), "getPanel", json!({}), Duration::from_millis(250))
            .unwrap_err();
        assert!(error.to_string().contains("не ответил"), "{error}");
        runtime.stop_all();

        let mut bad = manifest.clone();
        bad.id = "com.example.bad".into();
        bad.runtime.command = "definitely-not-installed-program-xyz".into();
        bad.runtime.args.clear();
        let error = match runtime.start(&bad, &module_dir, json!({}), &dir.path().join("data2"), &dir.path().join("bad.log")) {
            Ok(_) => panic!("starting a missing program must fail"),
            Err(error) => error,
        };
        assert!(error.to_string().contains("Не удалось запустить"), "{error}");
    }
}
