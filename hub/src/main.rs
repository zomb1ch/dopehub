#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod catalog;
mod events;
mod github;
mod models;
mod package;
mod paths;
mod runtime;
mod service;
mod update;

use std::env;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use anyhow::{anyhow, Context, Result};
use tao::dpi::LogicalSize;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::window::WindowBuilder;
use wry::WebViewBuilder;

use crate::events::{EventSink, UiEvent};
use crate::paths::AppPaths;
use crate::service::HubService;

const UI_HTML: &str = include_str!("../resources/index.html");

enum UserEvent {
    Hub(UiEvent),
}

fn main() {
    let started_at = Instant::now();
    let args: Vec<String> = env::args().skip(1).collect();

    if let Some(index) = args.iter().position(|a| a == "--run-elevated") {
        let Some(request) = args.get(index + 1) else {
            eprintln!("--run-elevated requires a request file path");
            std::process::exit(2);
        };
        std::process::exit(runtime::run_elevated_helper(std::path::Path::new(request)));
    }

    if args.first().is_some_and(|a| a == "--version" || a == "-V") {
        println!("DopeHub {}", env!("CARGO_PKG_VERSION"));
        return;
    }

    if let Some(index) = args.iter().position(|a| a == "--apply-update") {
        match parse_update_args(&args[index + 1..]) {
            Ok((pid, target)) => std::process::exit(update::run_apply_update(pid, &target)),
            Err(error) => {
                fatal_error(&format!("Некорректные параметры обновления: {error}"));
                std::process::exit(2);
            }
        }
    }

    #[cfg(windows)]
    let _single_instance = match acquire_single_instance() {
        Some(guard) => guard,
        None => {
            info_message("DopeHub уже запущен", "Приложение уже открыто. Переключитесь на его окно.");
            return;
        }
    };

    update::cleanup_old_executable();
    if let Err(error) = run_app(started_at) {
        fatal_error(&format!("DopeHub не смог запуститься.\n\n{error:#}"));
        std::process::exit(1);
    }
}

fn parse_update_args(args: &[String]) -> Result<(u32, PathBuf)> {
    let mut pid: Option<u32> = None;
    let mut target: Option<PathBuf> = None;
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--pid" => {
                let value = args.get(index + 1).ok_or_else(|| anyhow!("не указан pid"))?;
                pid = Some(value.parse::<u32>().context("pid должен быть числом")?);
                index += 2;
            }
            "--target" => {
                let value = args.get(index + 1).ok_or_else(|| anyhow!("не указан target"))?;
                target = Some(PathBuf::from(value));
                index += 2;
            }
            other => return Err(anyhow!("неизвестный аргумент {other}")),
        }
    }
    Ok((pid.ok_or_else(|| anyhow!("не указан pid"))?, target.ok_or_else(|| anyhow!("не указан target"))?))
}

fn run_app(started_at: Instant) -> Result<()> {
    let paths = Arc::new(AppPaths::discover()?);
    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    let events = EventSink::new(move |event| {
        let _ = proxy.send_event(UserEvent::Hub(event));
    });
    paths.ensure()?;
    package::append_hub_log(&paths, &format!("Запуск DopeHub {} ({})", env!("CARGO_PKG_VERSION"), paths.root.display()));

    let service = HubService::new(paths, events.clone(), started_at)?;

    let window = WindowBuilder::new()
        .with_title("DopeHub")
        .with_inner_size(LogicalSize::new(1320.0, 840.0))
        .with_min_inner_size(LogicalSize::new(1040.0, 680.0))
        .with_decorations(false)
        .with_resizable(true)
        .build(&event_loop)
        .context("Не удалось создать окно приложения")?;
    package::append_hub_log(&service.paths(), "Окно создано");

    let ipc_service = service.clone();
    #[allow(unused_mut)]
    let mut webview_builder = WebViewBuilder::new()
        .with_html(UI_HTML)
        .with_ipc_handler(move |request: wry::http::Request<String>| {
            ipc_service.handle_ipc(request.body().clone());
        })
        .with_background_color((10, 12, 17, 255))
        .with_devtools(cfg!(debug_assertions));
    // Debug builds can expose the WebView2 DevTools protocol on localhost for
    // automated UI tests. Release builds never enable it.
    #[cfg(all(windows, debug_assertions))]
    {
        use wry::WebViewBuilderExtWindows;
        if let Ok(port) = env::var("DOPE_HUB_DEBUG_PORT") {
            let port = port.trim();
            if !port.is_empty() && port.len() <= 5 && port.chars().all(|c| c.is_ascii_digit()) {
                webview_builder = webview_builder
                    .with_additional_browser_args(format!("--remote-debugging-port={port} --remote-allow-origins=*"));
            }
        }
    }
    let webview = webview_builder
        .build(&window)
        .context("Не удалось создать WebView2. Убедитесь, что в системе установлен компонент Microsoft Edge WebView2 Runtime.")?;
    package::append_hub_log(&service.paths(), "WebView2 создан");
    let mut webview = Some(webview);
    service.start_background();

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => {
                if let Some(view) = webview.take() {
                    drop(view);
                }
                service.shutdown();
                *control_flow = ControlFlow::Exit;
            }
            Event::UserEvent(UserEvent::Hub(event)) => match event {
                UiEvent::Response { .. } | UiEvent::Refresh | UiEvent::Toast { .. } => {
                    if let Some(view) = webview.as_ref() {
                        if let Ok(json) = serde_json::to_string(&event) {
                            let script = format!("window.__hubEvent && window.__hubEvent({json});");
                            let _ = view.evaluate_script(&script);
                        }
                    }
                }
                UiEvent::Window { action } => match action.as_str() {
                    "minimize" => window.set_minimized(true),
                    "maximize" => window.set_maximized(!window.is_maximized()),
                    "drag" => {
                        let _ = window.drag_window();
                    }
                    "close" => {
                        if let Some(view) = webview.take() {
                            drop(view);
                        }
                        service.shutdown();
                        *control_flow = ControlFlow::Exit;
                    }
                    _ => {}
                },
                UiEvent::Exit => {
                    if let Some(view) = webview.take() {
                        drop(view);
                    }
                    service.shutdown();
                    *control_flow = ControlFlow::Exit;
                }
            },
            _ => {}
        }
    });
    #[allow(unreachable_code)]
    Ok(())
}

#[cfg(windows)]
struct SingleInstanceGuard(windows_sys::Win32::Foundation::HANDLE);

#[cfg(windows)]
impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        unsafe {
            windows_sys::Win32::Foundation::CloseHandle(self.0);
        }
    }
}

#[cfg(windows)]
fn acquire_single_instance() -> Option<SingleInstanceGuard> {
    use std::hash::{Hash, Hasher};
    use windows_sys::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
    use windows_sys::Win32::System::Threading::CreateMutexW;

    let name = match env::var("DOPE_HUB_DATA_DIR") {
        Ok(dir) if !dir.trim().is_empty() => {
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            dir.to_lowercase().hash(&mut hasher);
            format!("Local\\DopeHub.Single.{:x}", hasher.finish())
        }
        _ => "Local\\DopeHub.Single".to_string(),
    };
    let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let handle = CreateMutexW(std::ptr::null(), 1, wide.as_ptr());
        if handle.is_null() {
            return Some(SingleInstanceGuard(handle));
        }
        if GetLastError() == ERROR_ALREADY_EXISTS {
            windows_sys::Win32::Foundation::CloseHandle(handle);
            None
        } else {
            Some(SingleInstanceGuard(handle))
        }
    }
}

#[cfg(windows)]
fn info_message(title: &str, body: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONINFORMATION, MB_OK};
    let title: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    let body: Vec<u16> = body.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        MessageBoxW(std::ptr::null_mut(), body.as_ptr(), title.as_ptr(), MB_OK | MB_ICONINFORMATION);
    }
}

#[cfg(not(windows))]
fn info_message(title: &str, body: &str) {
    eprintln!("{title}: {body}");
}

fn fatal_error(message: &str) {
    use std::io::Write as _;
    let log_path = env::temp_dir().join("dopehub-fatal.log");
    if let Ok(mut file) = fs::OpenOptions::new().create(true).append(true).open(&log_path) {
        let _ = writeln!(file, "[{}] {message}", chrono::Utc::now().to_rfc3339());
    }
    if cfg!(windows) {
        #[cfg(windows)]
        {
            use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};
            let body: Vec<u16> = message.encode_utf16().chain(std::iter::once(0)).collect();
            let title: Vec<u16> = "DopeHub".encode_utf16().chain(std::iter::once(0)).collect();
            unsafe {
                MessageBoxW(std::ptr::null_mut(), body.as_ptr(), title.as_ptr(), MB_OK | MB_ICONERROR);
            }
        }
    } else {
        eprintln!("{message}");
    }
}
