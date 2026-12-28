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
    #[cfg(windows)]
    TrayIcon(tray_icon::TrayIconEvent),
    #[cfg(windows)]
    TrayMenu(tray_icon::menu::MenuEvent),
    #[cfg(windows)]
    ShowWindow,
    #[cfg(windows)]
    QuitRequested,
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

    if args.iter().any(|a| a == "--quit") {
        #[cfg(windows)]
        let signaled = signal_quit_instance();
        #[cfg(not(windows))]
        let signaled = false;
        std::process::exit(if signaled { 0 } else { 1 });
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
            if !signal_existing_instance() {
                info_message("DopeHub уже запущен", "Приложение уже открыто. Переключитесь на его окно.");
            }
            return;
        }
    };

    update::cleanup_old_executable();
    #[cfg(windows)]
    let instance_events = match (_single_instance.show_event, _single_instance.quit_event) {
        (Some(show), Some(quit)) => Some((show, quit)),
        _ => None,
    };
    #[cfg(not(windows))]
    let instance_events = ();
    if let Err(error) = run_app(started_at, instance_events) {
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

#[cfg(windows)]
type InstanceEvents = Option<(windows_sys::Win32::Foundation::HANDLE, windows_sys::Win32::Foundation::HANDLE)>;
#[cfg(not(windows))]
type InstanceEvents = ();

fn run_app(started_at: Instant, instance_events: InstanceEvents) -> Result<()> {
    let paths = Arc::new(AppPaths::discover()?);
    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    #[cfg(windows)]
    if let Some((show_handle, quit_handle)) = instance_events {
        spawn_instance_listener(show_handle, quit_handle, proxy.clone());
    }
    let events = EventSink::new(move |event| {
        let _ = proxy.send_event(UserEvent::Hub(event));
    });
    #[cfg(windows)]
    {
        let tray_proxy = event_loop.create_proxy();
        tray_icon::TrayIconEvent::set_event_handler(Some(move |event| {
            let _ = tray_proxy.send_event(UserEvent::TrayIcon(event));
        }));
        let menu_proxy = event_loop.create_proxy();
        tray_icon::menu::MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |event| {
            let _ = menu_proxy.send_event(UserEvent::TrayMenu(event));
        })));
    }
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

    #[cfg(windows)]
    let mut tray_icon = match create_tray_icon() {
        Ok(icon) => Some(icon),
        Err(error) => {
            let message = format!("{error:#}");
            package::append_hub_log(&service.paths(), &format!("Трей недоступен: {message}"));
            service.notify("warning", "Трей недоступен", message);
            None
        }
    };
    #[cfg(windows)]
    let tray_available = tray_icon.is_some();
    #[cfg(not(windows))]
    let tray_available = false;

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => {
                if tray_available {
                    window.set_visible(false);
                } else {
                    #[cfg(windows)]
                    {
                        let _ = tray_icon.take();
                    }
                    if let Some(view) = webview.take() {
                        drop(view);
                    }
                    service.shutdown();
                    *control_flow = ControlFlow::Exit;
                }
            }
            #[cfg(windows)]
            Event::UserEvent(UserEvent::ShowWindow) => {
                show_main_window(&window);
            }
            #[cfg(windows)]
            Event::UserEvent(UserEvent::QuitRequested) => {
                let _ = tray_icon.take();
                if let Some(view) = webview.take() {
                    drop(view);
                }
                service.shutdown();
                *control_flow = ControlFlow::Exit;
            }
            #[cfg(windows)]
            Event::UserEvent(UserEvent::TrayIcon(event)) => {
                use tray_icon::{MouseButton, MouseButtonState, TrayIconEvent};
                let activate = match event {
                    TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } => true,
                    TrayIconEvent::DoubleClick { button: MouseButton::Left, .. } => true,
                    _ => false,
                };
                if activate {
                    show_main_window(&window);
                }
            }
            #[cfg(windows)]
            Event::UserEvent(UserEvent::TrayMenu(event)) => match event.id.0.as_str() {
                "show" => show_main_window(&window),
                "check-updates" => {
                    show_main_window(&window);
                    service.check_updates_from_tray();
                }
                "quit" => {
                    let _ = tray_icon.take();
                    if let Some(view) = webview.take() {
                        drop(view);
                    }
                    service.shutdown();
                    *control_flow = ControlFlow::Exit;
                }
                _ => {}
            },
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
                        if tray_available {
                            window.set_visible(false);
                        } else {
                            #[cfg(windows)]
                            {
                                let _ = tray_icon.take();
                            }
                            if let Some(view) = webview.take() {
                                drop(view);
                            }
                            service.shutdown();
                            *control_flow = ControlFlow::Exit;
                        }
                    }
                    _ => {}
                },
                UiEvent::Exit => {
                    #[cfg(windows)]
                    {
                        let _ = tray_icon.take();
                    }
                    if let Some(view) = webview.take() {
                        drop(view);
                    }
                    service.shutdown();
                    *control_flow = ControlFlow::Exit;
                }
            }
            _ => {}
        }
    });
    #[allow(unreachable_code)]
    Ok(())
}

#[cfg(windows)]
fn show_main_window(window: &tao::window::Window) {
    window.set_visible(true);
    window.set_minimized(false);
    window.set_focus();
}

#[cfg(windows)]
fn create_tray_icon() -> Result<tray_icon::TrayIcon> {
    use tray_icon::menu::{Menu, MenuItem, PredefinedMenuItem};
    use tray_icon::{Icon, TrayIconBuilder};

    let show = MenuItem::with_id("show", "Открыть DopeHub", true, None);
    let check = MenuItem::with_id("check-updates", "Проверить обновления", true, None);
    let quit = MenuItem::with_id("quit", "Выход", true, None);
    let menu = Menu::new();
    menu.append(&show).map_err(|error| anyhow!("пункт меню «Открыть»: {error}"))?;
    menu.append(&check).map_err(|error| anyhow!("пункт меню «Обновления»: {error}"))?;
    menu.append(&PredefinedMenuItem::separator()).map_err(|error| anyhow!("разделитель меню: {error}"))?;
    menu.append(&quit).map_err(|error| anyhow!("пункт меню «Выход»: {error}"))?;
    let icon = Icon::from_resource(1, None).map_err(|error| anyhow!("значок приложения (ресурс 1): {error}"))?;
    let tooltip = format!("DopeHub {} — модульный хаб", env!("CARGO_PKG_VERSION"));
    TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_tooltip(tooltip)
        .with_icon(icon)
        .with_menu_on_left_click(false)
        .build()
        .map_err(|error| anyhow!("{error}"))
}

#[cfg(windows)]
struct SingleInstanceGuard {
    mutex: windows_sys::Win32::Foundation::HANDLE,
    show_event: Option<windows_sys::Win32::Foundation::HANDLE>,
    quit_event: Option<windows_sys::Win32::Foundation::HANDLE>,
}

#[cfg(windows)]
impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        unsafe {
            windows_sys::Win32::Foundation::CloseHandle(self.mutex);
            if let Some(event) = self.show_event {
                windows_sys::Win32::Foundation::CloseHandle(event);
            }
            if let Some(event) = self.quit_event {
                windows_sys::Win32::Foundation::CloseHandle(event);
            }
        }
    }
}

#[cfg(windows)]
fn instance_suffix() -> String {
    use std::hash::{Hash, Hasher};
    match env::var("DOPE_HUB_DATA_DIR") {
        Ok(dir) if !dir.trim().is_empty() => {
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            dir.to_lowercase().hash(&mut hasher);
            format!(".{:x}", hasher.finish())
        }
        _ => String::new(),
    }
}

#[cfg(windows)]
fn instance_mutex_name() -> String {
    format!("Local\\DopeHub.Single{}", instance_suffix())
}

#[cfg(windows)]
fn instance_event_name() -> String {
    format!("Local\\DopeHub.Show{}", instance_suffix())
}

#[cfg(windows)]
fn instance_quit_event_name() -> String {
    format!("Local\\DopeHub.Quit{}", instance_suffix())
}

#[cfg(windows)]
fn create_named_event(name: &str) -> Option<windows_sys::Win32::Foundation::HANDLE> {
    use windows_sys::Win32::System::Threading::CreateEventW;
    let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
    let handle = unsafe { CreateEventW(std::ptr::null(), 0, 0, wide.as_ptr()) };
    if handle.is_null() {
        None
    } else {
        Some(handle)
    }
}

#[cfg(windows)]
fn create_show_event() -> Option<windows_sys::Win32::Foundation::HANDLE> {
    create_named_event(&instance_event_name())
}

#[cfg(windows)]
fn create_quit_event() -> Option<windows_sys::Win32::Foundation::HANDLE> {
    create_named_event(&instance_quit_event_name())
}

#[cfg(windows)]
fn acquire_single_instance() -> Option<SingleInstanceGuard> {
    use windows_sys::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
    use windows_sys::Win32::System::Threading::CreateMutexW;

    let name = instance_mutex_name();
    let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let handle = CreateMutexW(std::ptr::null(), 1, wide.as_ptr());
        if handle.is_null() {
            return Some(SingleInstanceGuard {
                mutex: handle,
                show_event: create_show_event(),
                quit_event: create_quit_event(),
            });
        }
        if GetLastError() == ERROR_ALREADY_EXISTS {
            windows_sys::Win32::Foundation::CloseHandle(handle);
            None
        } else {
            Some(SingleInstanceGuard {
                mutex: handle,
                show_event: create_show_event(),
                quit_event: create_quit_event(),
            })
        }
    }
}

/// Brings the already running hub back from the tray instead of showing
/// another "already running" message box when the user launches it again.
#[cfg(windows)]
fn signal_named_event(name: &str) -> bool {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{OpenEventW, SetEvent, EVENT_MODIFY_STATE};

    let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let handle = OpenEventW(EVENT_MODIFY_STATE, 0, wide.as_ptr());
        if handle.is_null() {
            return false;
        }
        let signaled = SetEvent(handle) != 0;
        CloseHandle(handle);
        signaled
    }
}

#[cfg(windows)]
fn signal_existing_instance() -> bool {
    signal_named_event(&instance_event_name())
}

#[cfg(windows)]
fn signal_quit_instance() -> bool {
    signal_named_event(&instance_quit_event_name())
}

#[cfg(windows)]
fn spawn_instance_listener(
    show_handle: windows_sys::Win32::Foundation::HANDLE,
    quit_handle: windows_sys::Win32::Foundation::HANDLE,
    proxy: tao::event_loop::EventLoopProxy<UserEvent>,
) {
    use windows_sys::Win32::Foundation::{HANDLE, WAIT_OBJECT_0};
    use windows_sys::Win32::System::Threading::WaitForMultipleObjects;

    let show_raw = show_handle as usize;
    let quit_raw = quit_handle as usize;
    let _ = std::thread::Builder::new().name("dopehub-instance".into()).spawn(move || loop {
        let handles = [show_raw as HANDLE, quit_raw as HANDLE];
        let result = unsafe { WaitForMultipleObjects(2, handles.as_ptr(), 0, 0xFFFF_FFFF) };
        if result == WAIT_OBJECT_0 {
            if proxy.send_event(UserEvent::ShowWindow).is_err() {
                break;
            }
        } else if result == WAIT_OBJECT_0 + 1 {
            let _ = proxy.send_event(UserEvent::QuitRequested);
            break;
        } else {
            break;
        }
    });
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

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    use windows_sys::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
    use windows_sys::Win32::System::Threading::WaitForSingleObject;

    fn unique_event_name(label: &str) -> String {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or_default();
        format!("Local\\DopeHub.Test.{label}.{}.{nanos}", std::process::id())
    }

    #[test]
    fn show_event_wakes_the_first_instance() {
        let name = unique_event_name("show");
        let handle = create_named_event(&name).expect("create named event");
        assert!(!signal_named_event("Local\\DopeHub.Test.DoesNotExist.0"));
        assert!(signal_named_event(&name));
        let result = unsafe { WaitForSingleObject(handle, 2000) };
        unsafe {
            CloseHandle(handle);
        }
        assert_eq!(result, WAIT_OBJECT_0, "auto-reset event should wake the first instance");
    }

    #[test]
    fn tray_icon_resource_is_embedded() {
        let icon = tray_icon::Icon::from_resource(1, None);
        assert!(icon.is_ok(), "icon resource 1 is missing for the tray icon");
    }

    #[test]
    fn quit_event_is_separate_from_the_show_event() {
        assert_ne!(instance_event_name(), instance_quit_event_name());
        let name = unique_event_name("quit");
        let handle = create_named_event(&name).expect("create named event");
        assert!(signal_named_event(&name));
        let result = unsafe { WaitForSingleObject(handle, 2000) };
        unsafe {
            CloseHandle(handle);
        }
        assert_eq!(result, WAIT_OBJECT_0, "auto-reset quit event should wake the first instance");
    }
}
