//! FileSign dialog state. The embedded view can only request named operations.
//! Paths always come from Explorer, drag and drop, or a native file dialog.
#[cfg(test)]
mod tests;
mod view;
mod window;
pub use window::run;

use crate::{
    crypto::{self, Verification},
    model::{self, Certificate, Mchd},
};
use serde::Deserialize;
use std::path::PathBuf;
use tao::{event_loop::EventLoopProxy, window::Window};

#[derive(Deserialize, Debug)]
#[serde(tag = "action", rename_all = "camelCase", deny_unknown_fields)]
enum Command {
    Ready,
    Resize { height: u32 },
    Drag,
    Minimize,
    Close,
    Open,
    Output,
    Original,
    Pick,
    Refresh,
    Filter { query: String },
    Apply { index: usize, query: String },
    Back,
    Proceed,
    Confirm,
    Reveal,
}

#[derive(Deserialize, Debug)]
struct Message {
    #[serde(default)]
    revision: u64,
    #[serde(flatten)]
    command: Command,
}

enum Event {
    Message(Message),
    Drop(PathBuf),
    Certificates(anyhow::Result<Vec<Certificate>>),
    Loaded(PathBuf, anyhow::Result<Vec<u8>>),
    Done(anyhow::Result<Verification>, Option<PathBuf>),
}

#[derive(Clone, Copy, PartialEq, Default)]
enum Screen {
    #[default]
    Form,
    Picker,
    Confirm {
        replace: bool,
    },
    Result,
}

#[derive(Default)]
struct App {
    screen: Screen,
    path: Option<PathBuf>,
    data: Vec<u8>,
    mchd: Option<Mchd>,
    output: Option<PathBuf>,
    original: Option<PathBuf>,
    notice: String,
    certs: Vec<Certificate>,
    selected: Option<usize>,
    auto: bool,
    loading: bool,
    busy: Option<&'static str>,
    report: Option<Verification>,
    success: Option<PathBuf>,
    error: String,
    demo: bool,
    revision: u64,
}

fn worker(proxy: &EventLoopProxy<Event>, job: impl FnOnce() -> Event + Send + 'static) {
    let proxy = proxy.clone();
    std::thread::spawn(move || {
        let _ = proxy.send_event(job());
    });
}

impl App {
    fn verify_mode(&self) -> bool {
        self.path
            .as_ref()
            .is_some_and(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("sig")))
    }

    fn eligible(&self, c: &Certificate) -> bool {
        // The example keeps the fixed dates from the mockup even after 2027.
        if self.demo {
            c.has_key && c.unavailable.is_none()
        } else {
            c.eligible()
        }
    }

    fn selected_cert(&self) -> Option<&Certificate> {
        self.selected.and_then(|i| self.certs.get(i))
    }

    fn mismatch(&self) -> bool {
        self.mchd
            .as_ref()
            .zip(self.selected_cert())
            .is_some_and(|(m, c)| !m.matches(c))
    }

    fn ready(&self) -> bool {
        self.busy.is_none()
            && self.path.is_some()
            && if self.verify_mode() {
                self.original.is_some()
            } else {
                !self.loading
                    && self.output.is_some()
                    && self.selected_cert().is_some_and(|c| self.eligible(c))
            }
    }

    fn auto_pick(&mut self) {
        self.selected = self
            .mchd
            .as_ref()
            .and_then(|m| model::auto_select(m, &self.certs));
        self.auto = self.selected.is_some();
    }

    fn apply(&mut self, index: usize, query: &str) {
        if self.screen == Screen::Picker
            && !self.loading
            && self
                .certs
                .get(index)
                .is_some_and(|c| self.eligible(c) && c.matches_query(query))
        {
            self.auto &= self.selected == Some(index);
            self.selected = Some(index);
            self.screen = Screen::Form;
            self.error.clear();
        }
    }

    fn refresh(&mut self, proxy: &EventLoopProxy<Event>) {
        if self.loading || self.demo || self.verify_mode() {
            return;
        }
        self.loading = true;
        self.error.clear();
        worker(proxy, || Event::Certificates(crypto::certificates()));
    }

    fn load(&mut self, path: PathBuf, proxy: &EventLoopProxy<Event>) {
        if self.busy.is_some()
            || self.demo
            || matches!(self.screen, Screen::Picker | Screen::Confirm { .. })
        {
            return;
        }
        // A failed read must never leave the old document ready to sign.
        self.screen = Screen::Form;
        self.path = None;
        self.output = None;
        self.original = None;
        self.data = vec![];
        self.mchd = None;
        self.selected = None;
        self.auto = false;
        self.notice.clear();
        self.error.clear();
        self.report = None;
        self.success = None;
        self.busy = Some("Открываем файл…");
        worker(proxy, move || {
            let r = crypto::read_file(&path);
            Event::Loaded(path, r)
        });
    }

    fn complete(&mut self, event: Event, proxy: &EventLoopProxy<Event>) {
        match event {
            Event::Certificates(result) => {
                self.loading = false;
                match result {
                    Ok(certs) => {
                        let previous = self
                            .selected_cert()
                            .filter(|_| !self.auto)
                            .map(|c| c.thumb.clone());
                        self.certs = certs;
                        if let Some(thumb) = previous {
                            self.selected = self
                                .certs
                                .iter()
                                .position(|c| c.thumb == thumb && c.eligible());
                        } else {
                            self.auto_pick();
                        }
                    }
                    Err(e) => {
                        self.certs.clear();
                        self.selected = None;
                        self.auto = false;
                        if !self.verify_mode() {
                            self.error = format!("Не удалось прочитать сертификаты. {e}");
                        }
                    }
                }
            }
            Event::Loaded(p, r) => {
                self.busy = None;
                match r {
                    Ok(bytes) => {
                        self.path = Some(p.clone());
                        self.data = bytes;
                        if self.verify_mode() {
                            let originals = model::originals(&p);
                            if originals.len() == 1 {
                                self.original = originals.into_iter().next();
                            } else if originals.len() > 1 {
                                self.notice =
                                    "Найдено несколько документов. Укажите исходный файл.".into();
                            }
                        } else {
                            self.output = model::signature_path(&p).ok();
                            if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("xml")) {
                                match model::parse_mchd(&self.data) {
                                    Ok(m) => self.mchd = m,
                                    Err(e) => self.notice = format!("Предпросмотр недоступен. {e}"),
                                }
                            }
                            self.refresh(proxy);
                        }
                    }
                    Err(e) => self.error = format!("Не удалось открыть файл. {e}"),
                }
            }
            Event::Done(r, path) => {
                self.busy = None;
                match r {
                    Ok(result) => {
                        self.report = Some(result);
                        self.success = path;
                        self.screen = Screen::Result;
                    }
                    Err(e) => self.error = format!("{e:#}"),
                }
            }
            _ => {}
        }
    }

    fn proceed(&mut self, proxy: &EventLoopProxy<Event>, confirmed: bool) {
        if !self.ready() {
            self.screen = Screen::Form;
            self.error = "Проверьте документ и доступность сертификата.".into();
            return;
        }
        self.error.clear();
        if self.demo {
            self.screen = Screen::Result;
            return;
        }
        if self.verify_mode() {
            let Some(p) = self.original.clone() else {
                return;
            };
            let sig = self.data.clone();
            self.busy = Some("Проверяем подпись и сертификат…");
            worker(proxy, move || {
                let r = crypto::read_file(&p).and_then(|d| crypto::verify(&d, &sig));
                Event::Done(r, None)
            });
            return;
        }
        let (Some(input), Some(output), Some(cert)) = (
            self.path.clone(),
            self.output.clone(),
            self.selected_cert().cloned(),
        ) else {
            return;
        };
        // Mismatch confirmation alone must never authorize replacing an existing file.
        let replace = match self.screen {
            Screen::Confirm { replace } if confirmed => replace,
            _ => {
                let replace = output.exists();
                if replace || self.mismatch() {
                    self.screen = Screen::Confirm { replace };
                    return;
                }
                false
            }
        };
        let data = self.data.clone();
        self.busy = Some("Подписываем файл…");
        self.screen = Screen::Form;
        worker(proxy, move || {
            let r = crypto::sign(&input, &output, &data, &cert, replace);
            Event::Done(r, Some(output))
        });
    }

    fn command(&mut self, cmd: Command, window: &Window, proxy: &EventLoopProxy<Event>) {
        if self.busy.is_some() {
            return;
        }
        let form = self.screen == Screen::Form;
        match cmd {
            Command::Open if form && !self.demo => {
                if let Some(p) = rfd::FileDialog::new()
                    .set_parent(window)
                    .set_title("Выберите документ или файл подписи")
                    .pick_file()
                {
                    self.load(p, proxy);
                }
            }
            Command::Output
                if form
                    && !self.demo
                    && let Some(path) = &self.output =>
            {
                let mut dialog = rfd::FileDialog::new()
                    .set_parent(window)
                    .set_title("Сохранить подпись")
                    .add_filter("Файл подписи", &["sig"])
                    .set_file_name(path.file_name().unwrap_or_default().to_string_lossy());
                if let Some(dir) = path.parent() {
                    dialog = dialog.set_directory(dir);
                }
                if let Some(p) = dialog.save_file() {
                    self.output = Some(p);
                    self.error.clear();
                }
            }
            Command::Original if form && self.verify_mode() && !self.demo => {
                if let Some(p) = rfd::FileDialog::new()
                    .set_parent(window)
                    .set_title("Выберите исходный документ")
                    .pick_file()
                {
                    self.original = Some(p);
                    self.notice.clear();
                    self.error.clear();
                }
            }
            Command::Pick if form && self.output.is_some() => self.screen = Screen::Picker,
            Command::Refresh if self.screen == Screen::Picker => self.refresh(proxy),
            Command::Apply { index, query } => self.apply(index, &query),
            Command::Back if !form => {
                self.screen = Screen::Form;
                self.success = None;
                self.report = None;
            }
            Command::Proceed if form => self.proceed(proxy, false),
            Command::Confirm if matches!(self.screen, Screen::Confirm { .. }) => {
                self.proceed(proxy, true)
            }
            Command::Reveal if let Some(p) = &self.success => {
                if let Err(e) = std::process::Command::new("explorer.exe")
                    .arg(format!("/select,{}", p.display()))
                    .spawn()
                {
                    self.error = format!("Не удалось открыть Проводник. {e}");
                }
            }
            _ => {}
        }
    }
}
