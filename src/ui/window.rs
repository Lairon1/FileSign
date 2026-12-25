use super::{
    App, Command, Event, Screen,
    draw::{Canvas, Fonts},
    layout::{self, Interaction, Page},
};
use anyhow::Result;
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};
use tao::{
    dpi::{LogicalSize, PhysicalPosition, PhysicalSize},
    event::{ElementState, Event as Native, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy},
    keyboard::{KeyCode, ModifiersState},
    platform::windows::{IconExtWindows, WindowBuilderExtWindows, WindowExtWindows},
    window::{CursorIcon, Icon, Theme, Window, WindowBuilder},
};
use windows::Win32::{
    Foundation::{HWND, POINT, RECT},
    Graphics::Gdi::{
        ClientToScreen, CreateRoundRectRgn, DeleteObject, GetMonitorInfoW,
        MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow, SetWindowRgn,
    },
    UI::WindowsAndMessaging::GetWindowRect,
};

#[cfg(test)]
#[path = "interaction_tests.rs"]
mod interaction_tests;

fn hwnd(window: &Window) -> HWND {
    HWND(window.hwnd() as _)
}
fn work_area(window: &Window) -> RECT {
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let ok = unsafe {
        let monitor = MonitorFromWindow(hwnd(window), MONITOR_DEFAULTTONEAREST);
        GetMonitorInfoW(monitor, &mut info).as_bool()
    };
    if ok {
        info.rcWork
    } else {
        RECT {
            left: 0,
            top: 0,
            right: 1024,
            bottom: 768,
        }
    }
}
fn dimensions(window: &Window) -> (f32, f32) {
    let r = work_area(window);
    let scale = window.scale_factor() as f32;
    (
        ((r.right - r.left) as f32 / scale)
            .floor()
            .clamp(300., 555.),
        ((r.bottom - r.top) as f32 / scale)
            .floor()
            .clamp(300., 570.),
    )
}
fn size_window(window: &Window, width: f32, height: f32) {
    let scale = window.scale_factor();
    let size: PhysicalSize<u32> = LogicalSize::new(width, height).to_physical(scale);
    let first = !window.is_visible();
    if !first && window.inner_size() == size {
        return;
    }
    let r = work_area(window);
    window.set_inner_size(size);
    let outer = window.outer_size();
    let x = (r.right - outer.width as i32).max(r.left);
    let y = (r.bottom - outer.height as i32).max(r.top);
    let pos = if !first && let Ok(p) = window.outer_position() {
        PhysicalPosition::new(p.x.clamp(r.left, x), p.y.clamp(r.top, y))
    } else {
        PhysicalPosition::new((r.left + x) / 2, (r.top + y) / 2)
    };
    window.set_outer_position(pos);
    // Windows owns the region after SetWindowRgn succeeds.
    let diameter = (22. * scale).round() as i32;
    unsafe {
        let mut origin = POINT::default();
        let mut bounds = RECT::default();
        let offset = if ClientToScreen(hwnd(window), &mut origin).as_bool()
            && GetWindowRect(hwnd(window), &mut bounds).is_ok()
        {
            (origin.x - bounds.left, origin.y - bounds.top)
        } else {
            (0, 0)
        };
        let region = CreateRoundRectRgn(
            offset.0,
            offset.1,
            offset.0 + size.width as i32 + 1,
            offset.1 + size.height as i32 + 1,
            diameter,
            diameter,
        );
        if !region.is_invalid() && SetWindowRgn(hwnd(window), region, true) == 0 {
            let _ = DeleteObject(region);
        }
    }
    if first {
        window.set_visible(true);
        window.set_focus();
    }
}

#[derive(Default)]
struct Dialog {
    app: App,
    ui: Interaction,
    page: Page,
    modifiers: ModifiersState,
    pointer: (f32, f32),
    focused: bool,
    tooltip_at: Option<Instant>,
    tick: Option<Instant>,
    done: bool,
}
impl Dialog {
    fn rebuild(&mut self, window: &Window, fonts: &Fonts) {
        let (w, h) = dimensions(window);
        let dark = window.theme() == Theme::Dark;
        self.page = layout::build(&self.app, &mut self.ui, fonts, w, h, dark);
        if !window.is_minimized() {
            size_window(window, w, self.page.height);
        }
        let now = Instant::now();
        if self.app.busy.is_some() {
            self.tick = Some(now + Duration::from_millis(100));
        } else if self.ui.focus == Some(Command::Search) && self.focused {
            self.tick = Some(now + Duration::from_millis(530));
        } else {
            self.tick = None;
        }
        window.request_redraw();
    }
    fn sync(&mut self, previous: Screen) {
        if previous != self.app.screen {
            self.ui.enter(&self.app);
            if previous == Screen::Picker {
                self.ui.focus = Some(Command::Pick);
            }
        }
        self.ui.pressed = None;
        self.ui.hover = None;
        self.ui.tooltip = false;
        self.tooltip_at = None;
        if !self.app.error.is_empty() {
            self.ui.scroll = f32::MAX;
        }
    }
    fn invoke(&mut self, cmd: Command, window: &Window, proxy: &EventLoopProxy<Event>) {
        use Command::*;
        if self.app.busy.is_some() && !matches!(cmd, Drag | Minimize) {
            return;
        }
        let previous = self.app.screen;
        match cmd {
            Close | Cancel => self.done = true,
            Minimize => window.set_minimized(true),
            Drag => {
                let _ = window.drag_window();
            }
            Search => {
                self.ui.focus = Some(Search);
                self.ui.caret = true;
            }
            Explain => self.ui.expanded = !self.ui.expanded,
            Clear => {
                self.ui.editor = Default::default();
                self.ui.focus = Some(Search);
                self.ui.caret = true;
                self.ui.scroll = 0.;
            }
            Radio(i) => {
                self.ui.draft = Some(i);
                self.ui.focus = Some(cmd);
                self.ui.reveal = true;
            }
            Apply => {
                if self.ui.can_apply(&self.app)
                    && let Some(i) = self.ui.draft
                {
                    self.app.apply(i, &self.ui.editor.text);
                }
            }
            Scroll => {}
            cmd => self.app.command(cmd, window, proxy),
        }
        self.sync(previous);
    }
    fn scroll(&mut self, delta: f32) {
        self.ui.scroll = (self.ui.scroll + delta).clamp(0., self.page.max_scroll);
        self.ui.tooltip = false;
        self.tooltip_at = None;
        self.ui.hover = None;
    }
    fn move_pointer(&mut self, fonts: &Fonts, window: &Window, x: f32, y: f32) -> bool {
        self.pointer = (x, y);
        if self.ui.pressed == Some(Command::Scroll) {
            let clip = self.page.clip;
            let thumb = (clip.h * clip.h / (clip.h + self.page.max_scroll)).max(18.);
            self.ui.scroll = ((y - clip.y - thumb / 2.) / (clip.h - thumb).max(1.)).clamp(0., 1.)
                * self.page.max_scroll;
            return true;
        }
        if self.ui.pressed == Some(Command::Search)
            && let Some(r) = self.page.bounds(Command::Search)
        {
            self.ui.editor.click(fonts, x - r.x - 12., true);
            return true;
        }
        let current = self.page.hit(x, y);
        if current == self.ui.hover {
            return false;
        }
        self.ui.hover = current;
        self.ui.tooltip = false;
        self.tooltip_at = current.map(|_| Instant::now() + Duration::from_millis(620));
        window.set_cursor_icon(match current {
            Some(Command::Search) => CursorIcon::Text,
            None | Some(Command::Drag) => CursorIcon::Default,
            _ => CursorIcon::Hand,
        });
        true
    }
    fn mouse(
        &mut self,
        state: ElementState,
        window: &Window,
        fonts: &Fonts,
        proxy: &EventLoopProxy<Event>,
    ) {
        let (x, y) = self.pointer;
        let cmd = self.page.hit(x, y);
        if state == ElementState::Pressed {
            self.ui.tooltip = false;
            self.tooltip_at = None;
            self.ui.focus = None;
            if cmd == Some(Command::Drag) {
                self.invoke(Command::Drag, window, proxy);
                return;
            }
            self.ui.pressed = cmd;
            if cmd == Some(Command::Search)
                && let Some(r) = self.page.bounds(Command::Search)
            {
                self.ui.focus = cmd;
                self.ui.caret = true;
                self.ui
                    .editor
                    .click(fonts, x - r.x - 12., self.modifiers.shift_key());
            }
            if cmd == Some(Command::Scroll) {
                self.move_pointer(fonts, window, x, y);
            }
        } else if self.ui.pressed.take() == cmd
            && let Some(cmd) = cmd
        {
            self.invoke(cmd, window, proxy);
        }
    }
    fn cycle(&mut self, reverse: bool, only_radios: bool) {
        let mut actions = vec![];
        let mut ordered: Vec<_> = self.page.hits.iter().collect();
        ordered.sort_by(|a, b| {
            a.bounds
                .y
                .total_cmp(&b.bounds.y)
                .then(a.bounds.x.total_cmp(&b.bounds.x))
        });
        for hit in ordered {
            let c = hit.cmd;
            if matches!(c, Command::Drag | Command::Scroll)
                || (only_radios && !matches!(c, Command::Radio(_)))
            {
                continue;
            }
            if !actions.contains(&c) {
                actions.push(c);
            }
        }
        if actions.is_empty() {
            return;
        }
        if reverse {
            actions.reverse();
        }
        let next = actions
            .iter()
            .position(|&c| Some(c) == self.ui.focus)
            .map_or(0, |i| (i + 1) % actions.len());
        let target = actions[next];
        self.ui.focus = Some(target);
        self.ui.reveal = true;
        self.ui.caret = true;
        if only_radios && let Command::Radio(i) = target {
            self.ui.draft = Some(i);
        }
    }
    fn key(
        &mut self,
        k: KeyCode,
        text: Option<&str>,
        repeat: bool,
        window: &Window,
        proxy: &EventLoopProxy<Event>,
    ) {
        use Command::*;
        use KeyCode::*;
        if self.app.busy.is_some() {
            return;
        }
        self.tooltip_at = None;
        self.ui.tooltip = false;
        match k {
            Escape if !repeat => self.invoke(
                if self.app.screen == Screen::Form {
                    Close
                } else {
                    Back
                },
                window,
                proxy,
            ),
            Tab => self.cycle(self.modifiers.shift_key(), false),
            F5 if self.app.screen == Screen::Picker && !repeat => {
                self.invoke(Refresh, window, proxy)
            }
            KeyO if self.modifiers.control_key() && !repeat && self.app.screen == Screen::Form => {
                self.invoke(Command::Open, window, proxy)
            }
            PageUp | PageDown => {
                self.scroll(self.page.clip.h * if k == PageUp { -0.9 } else { 0.9 })
            }
            ArrowUp | ArrowDown if self.app.screen == Screen::Picker => {
                self.cycle(k == ArrowUp, true)
            }
            ArrowUp | ArrowDown => self.scroll(if k == ArrowUp { -38. } else { 38. }),
            _ if self.ui.focus == Some(Search) => {
                let previous = self.ui.editor.text.clone();
                self.ui.editor.key(k, self.modifiers, text);
                self.ui.caret = true;
                if previous != self.ui.editor.text {
                    self.ui.scroll = 0.;
                }
            }
            Enter | NumpadEnter | Space if !repeat && let Some(cmd) = self.ui.focus => {
                self.invoke(cmd, window, proxy)
            }
            _ => {}
        }
    }
    fn event(
        &mut self,
        event: WindowEvent<'_>,
        window: &Window,
        fonts: &mut Fonts,
        proxy: &EventLoopProxy<Event>,
    ) -> bool {
        use WindowEvent::*;
        match event {
            CloseRequested => self.invoke(Command::Close, window, proxy),
            DroppedFile(path) => {
                if !self.app.demo
                    && self.app.busy.is_none()
                    && matches!(self.app.screen, Screen::Form | Screen::Result)
                {
                    self.app.load(path, proxy);
                    self.ui.enter(&self.app);
                }
            }
            Focused(focused) => {
                self.focused = focused;
                self.ui.pressed = None;
                self.ui.caret = focused;
                self.ui.tooltip = false;
                self.tooltip_at = None;
                if !focused {
                    self.modifiers = ModifiersState::default();
                }
            }
            CursorMoved { position, .. } => {
                let p = position.to_logical::<f32>(window.scale_factor());
                return self.move_pointer(fonts, window, p.x, p.y);
            }
            CursorLeft { .. } => {
                self.ui.hover = None;
                self.ui.tooltip = false;
                self.tooltip_at = None;
                self.pointer = (-1., -1.);
            }
            MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => self.mouse(state, window, fonts, proxy),
            MouseWheel { delta, .. } => self.scroll(match delta {
                MouseScrollDelta::LineDelta(_, lines) => -lines * 54.,
                MouseScrollDelta::PixelDelta(px) => -px.y as f32 / fonts.scale,
                _ => 0.,
            }),
            KeyboardInput {
                event,
                is_synthetic: false,
                ..
            } if event.state == ElementState::Pressed => {
                self.key(event.physical_key, event.text, event.repeat, window, proxy)
            }
            ReceivedImeText(text) if self.ui.focus == Some(Command::Search) => {
                self.ui.editor.insert(&text);
                self.ui.scroll = 0.;
            }
            ModifiersChanged(m) => {
                self.modifiers = m;
                return false;
            }
            ScaleFactorChanged { scale_factor, .. } => fonts.scale = scale_factor as f32,
            ThemeChanged(_) => {}
            _ => return false,
        }
        true
    }
}

pub fn run(path: Option<PathBuf>, demo: bool) -> Result<()> {
    let events = EventLoopBuilder::<Event>::with_user_event().build();
    let proxy = events.create_proxy();
    let window = WindowBuilder::new()
        .with_title("FileSign — Электронная подпись")
        .with_window_icon(Icon::from_resource(1, None).ok())
        .with_inner_size(LogicalSize::new(555., 493.))
        .with_visible(false)
        .with_decorations(false)
        .with_resizable(false)
        .with_maximizable(false)
        .with_undecorated_shadow(true)
        .with_drag_and_drop(true)
        .build(&events)?;
    let mut fonts = Fonts::new(window.scale_factor() as f32)?;
    let mut canvas = Canvas::new()?;
    let mut dialog = Dialog::default();
    if demo {
        dialog.app = App::example();
    } else if let Some(path) = path {
        dialog.app.load(path, &proxy);
    }
    let hint = Instant::now() + Duration::from_millis(320);
    let mut drawn = false;
    events.run(move |event, _, flow| {
        let now = Instant::now();
        let mut dirty = match event {
            Native::UserEvent(job) => {
                let prev = dialog.app.screen;
                let refreshed = matches!(job, Event::Certificates(_));
                dialog.app.complete(job, &proxy);
                if refreshed && dialog.app.screen == Screen::Picker {
                    dialog.ui.enter(&dialog.app);
                }
                dialog.sync(prev);
                true
            }
            Native::WindowEvent { event, .. } => dialog.event(event, &window, &mut fonts, &proxy),
            Native::RedrawRequested(_) if drawn && !window.is_minimized() => {
                let size = window.inner_size();
                let draw = |canvas: &Canvas| {
                    canvas.present(
                        hwnd(&window),
                        (size.width, size.height),
                        fonts.scale,
                        &dialog.page,
                    )
                };
                if draw(&canvas).is_err() {
                    match Canvas::new() {
                        Ok(fresh) if draw(&fresh).is_ok() => canvas = fresh,
                        _ => dialog.done = true,
                    }
                }
                false
            }
            _ => false,
        };
        if dialog.done {
            *flow = ControlFlow::Exit;
            return;
        }
        if !drawn && now < hint && (dialog.app.loading || dialog.app.busy.is_some()) {
            *flow = ControlFlow::WaitUntil(hint);
            return;
        }
        if dialog.tooltip_at.is_some_and(|t| t <= now) {
            dialog.tooltip_at = None;
            dialog.ui.tooltip = true;
            dirty = true;
        }
        if dialog.tick.is_some_and(|t| t <= now) {
            dialog.ui.caret = !dialog.ui.caret;
            dialog.ui.spinner = (dialog.ui.spinner + 1) % 10;
            dirty = true;
        }
        if dirty || !drawn {
            dialog.rebuild(&window, &fonts);
            drawn = true;
        }
        *flow = [dialog.tooltip_at, dialog.tick]
            .into_iter()
            .flatten()
            .min()
            .map_or(ControlFlow::Wait, ControlFlow::WaitUntil);
    })
}
