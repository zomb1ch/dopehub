use std::env;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::Duration;

/// Runs in a freshly downloaded copy of DopeHub.exe (`--apply-update`).
/// Waits for the previous instance to exit, swaps the executable and starts
/// the new version. Returns a process exit code.
pub fn run_apply_update(pid: u32, target: &Path) -> i32 {
    let target = if target.is_absolute() {
        target.to_path_buf()
    } else {
        match env::current_dir() {
            Ok(dir) => dir.join(target),
            Err(error) => return fail(&format!("Не удалось определить текущий каталог: {error}")),
        }
    };
    wait_for_exit(pid, Duration::from_secs(30));

    let old = append_suffix(&target, ".old");
    let _ = fs::remove_file(&old);
    let mut last_error: Option<String> = None;
    let mut ready = !target.exists();
    if !ready {
        for _ in 0..120 {
            match fs::rename(&target, &old) {
                Ok(()) => {
                    ready = true;
                    break;
                }
                Err(error) => {
                    last_error = Some(error.to_string());
                    if !target.exists() {
                        ready = true;
                        break;
                    }
                    thread::sleep(Duration::from_millis(100));
                }
            }
        }
    }
    if !ready {
        if let Some(error) = last_error {
            return fail(&format!(
                "Не удалось заменить DopeHub.exe. Возможно, приложение установлено в защищённую папку. Запустите установку в каталог пользователя.\n\n{error}"
            ));
        }
        return fail("Не удалось заменить DopeHub.exe: файл занят другим процессом.");
    }

    let source = match env::current_exe() {
        Ok(path) => path,
        Err(error) => {
            restore(&target, &old);
            return fail(&format!("Не удалось определить путь к загруженному обновлению: {error}"));
        }
    };
    if let Err(error) = fs::copy(&source, &target) {
        restore(&target, &old);
        return fail(&format!("Не удалось записать новую версию DopeHub.exe: {error}"));
    }
    if let Err(error) = Command::new(&target).spawn() {
        restore(&target, &old);
        return fail(&format!("Не удалось запустить обновлённый DopeHub: {error}"));
    }
    let _ = fs::remove_file(&old);
    let _ = fs::remove_file(&source);
    0
}

fn restore(target: &Path, old: &Path) {
    if !target.exists() && old.exists() {
        let _ = fs::rename(old, target);
    }
}

fn append_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut value = OsString::from(path.as_os_str());
    value.push(suffix);
    PathBuf::from(value)
}

/// Removes a leftover `.old` executable after a successful self-update.
pub fn cleanup_old_executable() {
    if let Ok(exe) = env::current_exe() {
        let old = append_suffix(&exe, ".old");
        if old.exists() {
            let _ = thread::spawn(move || {
                for _ in 0..20 {
                    if fs::remove_file(&old).is_ok() {
                        break;
                    }
                    thread::sleep(Duration::from_millis(150));
                }
            });
        }
    }
}

#[cfg(windows)]
fn wait_for_exit(pid: u32, timeout: Duration) {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{OpenProcess, WaitForSingleObject};
    const SYNCHRONIZE: u32 = 0x0010_0000;
    unsafe {
        let handle = OpenProcess(SYNCHRONIZE, 0, pid);
        if !handle.is_null() {
            WaitForSingleObject(handle, timeout.as_millis() as u32);
            CloseHandle(handle);
        } else {
            thread::sleep(Duration::from_millis(500));
        }
    }
}

#[cfg(not(windows))]
fn wait_for_exit(_pid: u32, _timeout: Duration) {
    thread::sleep(Duration::from_millis(800));
}

#[cfg(windows)]
fn show_error(message: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};
    let text: Vec<u16> = message.encode_utf16().chain(std::iter::once(0)).collect();
    let caption: Vec<u16> = "DopeHub — обновление".encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        MessageBoxW(std::ptr::null_mut(), text.as_ptr(), caption.as_ptr(), MB_OK | MB_ICONERROR);
    }
}

#[cfg(not(windows))]
fn show_error(message: &str) {
    eprintln!("DopeHub update error: {message}");
}

fn fail(message: &str) -> i32 {
    show_error(message);
    1
}
