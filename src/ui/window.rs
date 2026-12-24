use super::{App, Command, Event, Message, Screen};
use anyhow::{Context, Result, ensure};
use std::{
    borrow::Cow,
    path::PathBuf,
    time::{Duration, Instant},
};
use tao::{
    dpi::{LogicalSize, PhysicalPosition, PhysicalSize},
    event::{Event as Native, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy},
    platform::windows::{IconExtWindows, WindowBuilderExtWindows, WindowExtWindows},
    window::{Icon, Window, WindowBuilder},
};
use windows::Win32::{
    Foundation::HWND,
    Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow},
};
use windows_core::HSTRING;
use wry::{
    WebContext, WebView, WebViewBuilder, WebViewBuilderExtWindows, WebViewExtWindows,
    http::Response,
};

// Wry maps filesign://localhost/ to this origin inside WebView2.
// Resources come exclusively from the executable. No HTTP server or file URL.
const ORIGIN: &str = "https://filesign.localhost/";
pub(super) fn resource(path: &str) -> Response<Cow<'static, [u8]>> {
    let (status, mime, body) = match path {
        "/" => (200, "text/html", include_str!("index.html")),
        "/style.css" => (200, "text/css", include_str!("style.css")),
        "/dialog.js" => (200, "text/javascript", include_str!("dialog.js")),
        _ => (404, "text/plain", ""),
    };
    Response::builder()
        .status(status)
        .header("Content-Type", format!("{mime}; charset=utf-8"))
        .header("X-Content-Type-Options", "nosniff")
        .header("Cache-Control", "no-store")
        .header("Content-Security-Policy", "default-src 'none'; script-src 'self'; style-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'")
        .body(Cow::Borrowed(body.as_bytes())).unwrap()
}

fn build_view(window: &Window, proxy: EventLoopProxy<Event>) -> Result<WebView> {
    let profile = PathBuf::from(std::env::var_os("LOCALAPPDATA").context("LOCALAPPDATA")?)
        .join("FileSign")
        .join("WebView2");
    let mut context = WebContext::new(Some(profile));
    let drop_proxy = proxy.clone();
    let view = WebViewBuilder::new_with_web_context(&mut context)
        .with_custom_protocol("filesign".into(), |_, request| {
            resource(request.uri().path())
        })
        .with_https_scheme(true)
        .with_url("filesign://localhost/")
        .with_navigation_handler(|url| url == ORIGIN)
        .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny)
        .with_permission_handler(|_| wry::PermissionResponse::Deny)
        .with_download_started_handler(|_, _| false)
        .with_incognito(true)
        .with_general_autofill_enabled(false)
        .with_browser_accelerator_keys(false)
        .with_default_context_menus(false)
        .with_additional_browser_args("--disable-features=msWebOOUI,msPdfOOUI")
        .with_hotkeys_zoom(false)
        .with_devtools(false)
        .with_transparent(true)
        .with_ipc_handler(move |req| {
            if req.uri() == ORIGIN
                && req.body().len() <= 8192
                && let Ok(msg) = serde_json::from_str::<Message>(req.body())
            {
                let _ = proxy.send_event(Event::Message(msg));
            }
        })
        .with_drag_drop_handler(move |event| {
            if let wry::DragDropEvent::Drop { mut paths, .. } = event
                && paths.len() == 1
            {
                let _ = drop_proxy.send_event(Event::Drop(paths.remove(0)));
            }
            true
        })
        .build(window)?;
    // No scriptable native objects. Only typed messages from the embedded UI.
    unsafe {
        let settings = view.webview().Settings()?;
        settings.SetAreHostObjectsAllowed(false)?;
        settings.SetAreDefaultScriptDialogsEnabled(false)?;
    }
    Ok(view)
}

fn send(view: &WebView, data: serde_json::Value) -> Result<()> {
    ensure!(view.url()? == ORIGIN, "Неизвестный адрес интерфейса");
    let json = HSTRING::from(data.to_string());
    unsafe { view.webview().PostWebMessageAsJson(&json)? };
    Ok(())
}

fn resize(window: &Window, height: u32) {
    let scale = window.scale_factor();
    let mut size: PhysicalSize<u32> =
        LogicalSize::new(555., height.clamp(210, 570) as f64).to_physical(scale);
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // Query the work area on the actual monitor, including a non-default taskbar.
    let ok = unsafe {
        let monitor = MonitorFromWindow(HWND(window.hwnd() as _), MONITOR_DEFAULTTONEAREST);
        GetMonitorInfoW(monitor, &mut info).as_bool()
    };
    if ok {
        let r = info.rcWork;
        size.width = size.width.min((r.right - r.left).max(1) as u32);
        size.height = size.height.min((r.bottom - r.top).max(1) as u32);
        let right = r.right - size.width as i32;
        let bottom = r.bottom - size.height as i32;
        let pos = if window.is_visible()
            && let Ok(p) = window.outer_position()
        {
            PhysicalPosition::new(p.x.clamp(r.left, right), p.y.clamp(r.top, bottom))
        } else {
            PhysicalPosition::new((r.left + right) / 2, (r.top + bottom) / 2)
        };
        if window.outer_position().ok() != Some(pos) {
            window.set_outer_position(pos);
        }
    }
    if window.inner_size() != size {
        window.set_inner_size(size);
    }
}

fn builder() -> WindowBuilder {
    WindowBuilder::new()
        .with_title("FileSign — Электронная подпись")
        .with_window_icon(Icon::from_resource(1, None).ok())
        .with_inner_size(LogicalSize::new(555., 493.))
        .with_visible(false)
        .with_decorations(false)
        .with_resizable(false)
        .with_maximizable(false)
        .with_transparent(true)
        .with_undecorated_shadow(true)
}

pub fn run(path: Option<PathBuf>, demo: bool) -> Result<()> {
    let event_loop = EventLoopBuilder::<Event>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    let window = builder().build(&event_loop)?;
    let mut app = if demo { App::example() } else { App::default() };
    if !demo && let Some(path) = path {
        app.load(path, &proxy);
    }
    let view = build_view(&window, proxy.clone())?;
    let mut ready = false;
    let mut shown = false;
    let mut measured = false;
    let loading_hint = Instant::now() + Duration::from_millis(350);
    let deadline = Instant::now() + Duration::from_secs(15);
    event_loop.run(move |event, _, flow| {
        if measured
            && !shown
            && (Instant::now() >= loading_hint || (app.busy.is_none() && !app.loading))
        {
            window.set_visible(true);
            window.set_focus();
            let _ = view.focus();
            shown = true;
        }
        *flow = if shown {
            ControlFlow::Wait
        } else if measured {
            ControlFlow::WaitUntil(loading_hint)
        } else {
            ControlFlow::WaitUntil(deadline)
        };
        if !shown && Instant::now() > deadline {
            *flow = ControlFlow::Exit;
            rfd::MessageDialog::new()
                .set_title("FileSign")
                .set_level(rfd::MessageLevel::Error)
                .set_description(
                    "Окно не загрузилось. Проверьте установку Microsoft Edge WebView2 Runtime.",
                )
                .show();
            return;
        }
        let event = match event {
            Native::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => Event::Message(Message {
                command: Command::Close,
                revision: app.revision,
            }),
            Native::UserEvent(e) => e,
            _ => return,
        };
        match event {
            Event::Message(Message { command, revision }) => match command {
                Command::Ready => ready = true,
                Command::Close => {
                    if app.busy.is_none() {
                        *flow = ControlFlow::Exit;
                    }
                    return;
                }
                Command::Minimize => {
                    window.set_minimized(true);
                    return;
                }
                Command::Drag => {
                    let _ = window.drag_window();
                    return;
                }
                Command::Resize { height } if ready && revision == app.revision => {
                    resize(&window, height);
                    measured = true;
                    if !shown {
                        *flow = ControlFlow::Poll;
                    }
                    return;
                }
                _ if revision != app.revision || !ready => return,
                Command::Filter { query } if app.screen == Screen::Picker => {
                    let _ = send(&view, app.filter(&query));
                    return;
                }
                cmd => app.command(cmd, &window, &proxy),
            },
            Event::Drop(path) => app.load(path, &proxy),
            job => app.complete(job, &proxy),
        }
        if ready {
            app.revision += 1;
            if let Err(e) = send(&view, app.state()) {
                eprintln!("FileSign UI: {e}");
            }
        }
    })
}

#[cfg(test)]
#[path = "preview.rs"]
mod preview;
