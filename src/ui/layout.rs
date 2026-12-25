//! Position controls and paint from the same rectangles, in logical pixels.
use super::{App, Certificate, Command, Mchd, Screen, draw::*, editor::Editor, model};
use Font::*;
use std::path::Path;

#[derive(Clone, Copy)]
struct Palette {
    ink: Color,
    sub: Color,
    surface: Color,
    pane: Color,
    rule: Color,
    brand: Color,
    on_brand: Color,
    good: Color,
    warn: Color,
    bad: Color,
    hover: Color,
}
const LIGHT: Palette = Palette {
    ink: 0x192839,
    sub: 0x506173,
    surface: 0xffffff,
    pane: 0xf5f7fb,
    rule: 0xdce2e9,
    brand: 0x075eb9,
    on_brand: 0xffffff,
    good: 0x116745,
    warn: 0x925411,
    bad: 0xb22434,
    hover: 0xe8f0fa,
};
const DARK: Palette = Palette {
    ink: 0xf3f6fa,
    sub: 0xb4c1ce,
    surface: 0x22282f,
    pane: 0x1a2027,
    rule: 0x404953,
    brand: 0x8ec6ff,
    on_brand: 0x092541,
    good: 0x83d6af,
    warn: 0xffd298,
    bad: 0xff9a9e,
    hover: 0x314251,
};
fn blend(a: Color, b: Color, f: f32) -> Color {
    let mut result = 0;
    for shift in [0, 8, 16] {
        let channel = |c: Color| ((c >> shift) & 255u32) as f32;
        result |= ((channel(a) * (1. - f) + channel(b) * f).round() as u32) << shift;
    }
    result
}
fn identity(c: &Certificate) -> String {
    let inn = if c.inn.is_empty() {
        &c.personal_inn
    } else {
        &c.inn
    };
    let mut parts = Vec::new();
    if !c.org.is_empty() {
        parts.push(c.org.clone());
    }
    if !inn.is_empty() {
        parts.push(format!("ИНН {inn}"));
    }
    parts.join(" · ")
}
fn detail(c: &Certificate) -> String {
    let mut s = c.period().replace('—', "–");
    if !c.serial.is_empty() {
        s.push_str(&format!(" · № {}", c.serial));
    }
    s
}
fn name(p: &Path) -> String {
    p.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}
fn folder(p: &Path) -> String {
    p.parent()
        .map_or_else(String::new, |d| d.display().to_string())
}

#[derive(Default)]
pub struct Interaction {
    pub editor: Editor,
    pub draft: Option<usize>,
    pub expanded: bool,
    pub hover: Option<Command>,
    pub pressed: Option<Command>,
    pub focus: Option<Command>,
    pub scroll: f32,
    pub reveal: bool,
    pub caret: bool,
    pub tooltip: bool,
    pub spinner: usize,
}
impl Interaction {
    pub fn enter(&mut self, app: &App) {
        *self = Self::default();
        if app.screen == Screen::Picker {
            self.draft = app.selected;
            self.focus = Some(Command::Search);
            self.reveal = true;
            self.caret = true;
        }
    }
    pub fn can_apply(&self, app: &App) -> bool {
        !app.loading
            && self
                .draft
                .and_then(|i| app.certs.get(i))
                .is_some_and(|c| app.eligible(c) && c.matches_query(&self.editor.text))
    }
}
pub struct Hit {
    pub bounds: Rect,
    pub cmd: Command,
    tip: String,
    scrolls: bool,
}
#[derive(Default)]
pub struct Page {
    pub fixed: Layer,
    pub content: Layer,
    pub overlay: Layer,
    pub background: Color,
    pub height: f32,
    pub clip: Rect,
    pub scroll: f32,
    pub max_scroll: f32,
    pub hits: Vec<Hit>,
}
impl Page {
    pub fn hit(&self, x: f32, y: f32) -> Option<Command> {
        self.hits
            .iter()
            .rev()
            .find(|h| (!h.scrolls || self.clip.contains(x, y)) && h.bounds.contains(x, y))
            .map(|h| h.cmd)
    }
    pub fn bounds(&self, cmd: Command) -> Option<Rect> {
        self.hits.iter().find(|h| h.cmd == cmd).map(|h| h.bounds)
    }
}
struct Layout<'a> {
    fonts: &'a Fonts,
    ui: &'a mut Interaction,
    p: Palette,
    page: Page,
    layer: Layer,
    y: f32,
    width: f32,
    left: f32,
    w: f32,
    max_h: f32,
    short: bool,
    buttons: Vec<(&'static str, Command, bool)>,
}
pub fn build(
    app: &App,
    ui: &mut Interaction,
    fonts: &Fonts,
    width: f32,
    max_h: f32,
    dark: bool,
) -> Page {
    let left = if width <= 435. { 16. } else { 23. };
    let short = app.screen == Screen::Form && app.output.is_some() && max_h < 494.;
    let mut l = Layout {
        fonts,
        ui,
        p: if dark { DARK } else { LIGHT },
        page: Page::default(),
        layer: Layer::default(),
        y: if short { 52. } else { 59. },
        width,
        left,
        w: width - 2. * left,
        max_h,
        short,
        buttons: vec![],
    };
    match app.screen {
        Screen::Picker => l.picker(app),
        Screen::Confirm { replace } => l.confirm(app, replace),
        Screen::Result => l.result(app),
        Screen::Form => {
            if let Some(path) = &app.path {
                if app.verify_mode() {
                    l.verify(app, path)
                } else {
                    l.sign(app, path)
                }
            } else {
                l.empty(app)
            }
            l.status(&app.notice, l.p.sub);
        }
    }
    if app.screen != Screen::Picker {
        l.status(&app.error, l.p.bad);
        if app.busy.is_some() && app.output.is_some() {
            l.status("Введите PIN в окне КриптоПро или отмените запрос.", l.p.sub);
        }
    }
    l.finish(app)
}

impl Layout<'_> {
    fn label(&mut self, x: f32, y: f32, s: &str, f: Font, c: Color) {
        self.layer.text(x, y, self.fonts.line(s, f), c);
    }
    fn hit(&mut self, cmd: Command, bounds: Rect, tip: impl Into<String>) {
        self.page.hits.push(Hit {
            cmd,
            bounds,
            tip: tip.into(),
            scrolls: false,
        });
    }
    fn hot(&self, c: Command) -> bool {
        self.ui.hover == Some(c)
    }
    fn title(&mut self, label: &str, color: Color) {
        let t = self.fonts.wrap(label, Heading, self.w);
        let h = t.h;
        self.layer.text(self.left, self.y, t, color);
        self.y += h + if self.short { 7. } else { 11. };
    }
    fn paragraph(&mut self, s: &str, f: Font, color: Color) {
        let t = self.fonts.wrap(s, f, self.w);
        let h = t.h;
        self.layer.text(self.left, self.y, t, color);
        self.y += h;
    }
    fn status(&mut self, s: &str, color: Color) {
        if !s.is_empty() {
            self.y += 12.;
            self.paragraph(s, Note, color);
        }
    }
    fn doc(&mut self, path: &Path, change: bool, demo: bool) {
        let x = self.left;
        let y = self.y;
        let ink = self.p.brand;
        let filename = name(path);
        let ext = path.extension().unwrap_or_default().to_string_lossy();
        let pos = |a: f32, b: f32| (x + 0.9 * a, y + 0.5 + 0.9 * b);
        self.layer.path(
            &[
                pos(4., 2.),
                pos(19., 2.),
                pos(28., 11.),
                pos(28., 38.),
                pos(4., 38.),
                pos(4., 2.),
            ],
            1.45,
            ink,
        );
        self.layer
            .path(&[pos(19., 2.), pos(19., 12.), pos(28., 12.)], 1.45, ink);
        if ext.eq_ignore_ascii_case("xml") {
            self.layer
                .path(&[pos(12., 20.), pos(8., 24.), pos(12., 28.)], 1.45, ink);
            self.layer
                .path(&[pos(20., 20.), pos(24., 24.), pos(20., 28.)], 1.45, ink);
            self.layer.line(pos(17., 18.), pos(15., 30.), 1.45, ink);
        } else if ext.eq_ignore_ascii_case("sig") {
            self.layer
                .path(&[pos(10., 24.), pos(14., 28.), pos(22., 19.)], 1.45, ink);
        } else {
            for i in [19., 24., 29.] {
                self.layer.line(
                    pos(10., i),
                    pos(if i == 29. { 17. } else { 22. }, i),
                    1.45,
                    ink,
                );
            }
        }
        let hot = change && self.hot(Command::Open);
        self.layer.text(
            x + 41.,
            y,
            self.fonts.fit(&filename, Strong, self.w - 41., 12),
            if hot { ink } else { self.p.ink },
        );
        let mut dir = folder(path);
        if demo {
            dir = dir.replace('\\', " \\ ");
        }
        self.layer.text(
            x + 41.,
            y + 20.,
            self.fonts.fit(&dir, Small, self.w - 41., 30),
            self.p.sub,
        );
        if change {
            self.hit(
                Command::Open,
                rect(x, y, self.w, 37.),
                format!("{}\nНажмите, чтобы выбрать другой файл", path.display()),
            );
        }
        self.y += 37.;
    }
    fn info(&mut self, m: &Mchd) {
        self.y += if self.short { 9. } else { 15. };
        let narrow = self.width <= 435.;
        let pad = if self.short { 9. } else { 13. };
        let mut rows = Vec::new();
        let x = self.left + 15.;
        let offset = if narrow { 0. } else { 133. };
        let mut y = self.y + pad;
        let period = if m.issued.is_empty() || m.until.is_empty() {
            "Не удалось определить".into()
        } else {
            format!("{} – {}", m.issued, m.until)
        };
        let rep = if m.representatives.len() > 1 {
            "Представители"
        } else {
            "Представитель"
        };
        let reps = m.representatives.join(" · ");
        for (i, (label, value)) in [
            ("Доверитель", m.issuer.as_str()),
            (rep, reps.as_str()),
            ("Срок действия", period.as_str()),
        ]
        .into_iter()
        .enumerate()
        {
            if i != 0 {
                y += if self.short { 4.5 } else { 6.5 };
            }
            let t = self.fonts.wrap(
                if value.is_empty() {
                    "Не указано"
                } else {
                    value
                },
                Medium,
                self.w - offset - 30.,
            );
            let dy = if narrow { 18. } else { 0. };
            let h = t.h;
            rows.push((y, label, t, dy));
            y += h + dy;
        }
        self.layer.panel(
            rect(self.left, self.y, self.w, y + pad - self.y),
            7.,
            self.p.pane,
            None,
        );
        for (i, (y, key, t, dy)) in rows.into_iter().enumerate() {
            let y = if i == 2 { y + 1. } else { y };
            self.label(
                x,
                y.round(),
                key,
                if narrow { Tiny } else { Body },
                self.p.sub,
            );
            self.layer.text(x + offset, (y + dy).round(), t, self.p.ink);
        }
        self.y = y + pad;
        if let Some(note) = &m.manual_reason {
            self.status(note, self.p.warn);
        }
    }
    fn section(&mut self, s: &str, cmd: Command) {
        let y = self.y + if self.short { 4. } else { 9. };
        self.label(self.left, y + 8., s, Label, self.p.ink);
        self.link("Изменить", cmd, y + 9.);
        self.y = y + if self.short { 35. } else { 37. };
    }
    fn link(&mut self, s: &str, cmd: Command, y: f32) {
        let t = self.fonts.line(s, Label);
        let x = self.left + self.w - t.w;
        let w = t.w;
        self.layer.text(x, y, t, self.p.brand);
        if self.hot(cmd) {
            self.layer.fill(rect(x, y + 15., w, 1.), self.p.brand);
        }
        self.hit(cmd, rect(x - 6., y - 6., w + 10., 30.), "");
    }
    fn key(&mut self, app: &App) {
        self.section("Сертификат подписанта", Command::Pick);
        let cert = app.selected_cert();
        let (mut who, mut org, mut expiry, mut tip) =
            (String::new(), String::new(), String::new(), String::new());
        let mut good = false;
        if let Some(c) = cert {
            who.push_str(if c.name.is_empty() {
                "Без имени"
            } else {
                &c.name
            });
            org = if c.org.is_empty() {
                identity(c)
            } else {
                c.org.clone()
            };
            if org.is_empty() {
                org = format!("№ {}", c.serial);
            }
            good = app.eligible(c);
            expiry = if good {
                format!("Действует до {}", model::date(c.until))
            } else {
                app.reason(app.selected.unwrap(), c).into()
            };
            tip = format!("{}\n{}\n{}", who, identity(c), detail(c));
        } else {
            who.push_str(if app.loading {
                "Загружаем сертификаты…"
            } else {
                "Выбрать сертификат"
            });
            org.push_str(
                if !app.loading && app.mchd.as_ref().is_some_and(|m| m.manual_reason.is_none()) {
                    "Нет однозначного совпадения с данными МЧД."
                } else {
                    "Поиск по ФИО, организации, ИНН или серийному номеру"
                },
            );
        }
        let inner = self.w - 30.;
        let title = self.fonts.wrap(&who, Strong, inner);
        let small = self.fonts.wrap(&org, Small, inner);
        let status = self.fonts.wrap(&expiry, Tiny, inner - 12.);
        let stacked = cert.is_some() && title.w.max(small.w) + status.w + 24. > inner;
        let top = if self.short { 9. } else { 12. };
        let block = (title.h + small.h).round();
        let height = 2. * top + block - 1. + if stacked { 6. + status.h } else { 0. };
        let r = rect(self.left, self.y, self.w, height);
        let edge = if self.hot(Command::Pick) {
            self.p.brand
        } else {
            self.p.rule
        };
        self.layer.panel(r, 7., self.p.surface, Some(edge));
        let y = self.y + top;
        let x = self.left + 15.;
        let h = title.h;
        self.layer.text(x, y, title, self.p.ink);
        self.layer.text(x, y + h, small, self.p.sub);
        if cert.is_some() {
            let tx = if stacked {
                x + 12.
            } else {
                x + inner - status.w
            };
            let ty = if stacked {
                y + block + 6.
            } else {
                self.y + (height - status.h) / 2.
            };
            let c = if good { self.p.good } else { self.p.bad };
            self.layer
                .panel(rect(tx - 12., ty + 5., 7., 7.), 3.5, c, None);
            self.layer.text(tx, ty, status, c);
        }
        self.hit(Command::Pick, r, tip);
        self.y += height;
        if let Some(c) = cert {
            self.y += 7.;
            let s = if app.auto {
                "Сертификат выбран по данным МЧД"
            } else {
                "Сертификат выбран вручную"
            };
            let color = if app.mismatch() {
                self.p.warn
            } else {
                self.p.brand
            };
            let x = self.left;
            let y = self.y + 9.;
            for i in 0..7 {
                let n = i as f32;
                let b = if self.ui.expanded {
                    rect(x + n * 0.55, y - 3. + n, 8. - 1.1 * n, 1.)
                } else {
                    rect(x + n, y - 4. + n * 0.6, 1., 8. - 1.2 * n)
                };
                self.layer.fill(b, color);
            }
            self.label(x + 14., self.y, s, Label, color);
            self.hit(Command::Explain, rect(x, self.y, self.w, 18.), "");
            self.y += 18.;
            if self.ui.expanded {
                let why = app.explanation();
                if !why.is_empty() {
                    self.y += 6.;
                    self.paragraph(&why, Note, self.p.sub);
                }
                self.y += 6.;
                self.paragraph(
                    &format!("{} · {}", identity(c), detail(c)),
                    Note,
                    self.p.sub,
                );
            }
            if app.mismatch() {
                self.status(
                    "Сверьте подписанта с доверенностью перед подписанием.",
                    self.p.warn,
                );
            }
        }
    }
    fn destination(&mut self, p: &Path, path: &Path, change: bool) {
        self.y += if self.short { 7. } else { 13. };
        let label = self.fonts.line("Файл подписи", Note);
        let mut dx = label.w + 11.;
        self.layer.text(self.left, self.y, label, self.p.sub);
        if self.width <= 435. {
            self.y += 21.;
            dx = 0.;
        }
        let x = self.left + dx;
        let t = self.fonts.fit(&name(p), Caption, self.w - dx, 12);
        if change {
            self.hit(
                Command::Output,
                rect(x, self.y, t.w, 18.),
                format!("{}\nИзменить место сохранения", p.display()),
            );
        }
        self.layer.text(
            x,
            self.y,
            t,
            if change && self.hot(Command::Output) {
                self.p.brand
            } else {
                self.p.ink
            },
        );
        self.y += 18.;
        if p.parent() != path.parent() {
            self.paragraph(&folder(p), Small, self.p.sub);
        }
    }
    fn sign(&mut self, app: &App, path: &Path) {
        self.title(
            if app.mchd.is_some() {
                "Подписать доверенность"
            } else {
                "Подписать файл"
            },
            self.p.ink,
        );
        self.doc(path, !app.demo, app.demo);
        if let Some(m) = &app.mchd {
            self.info(m);
        }
        self.key(app);
        if let Some(out) = &app.output {
            self.destination(out, path, !app.demo);
        }
        self.buttons = vec![
            ("Отмена", Command::Cancel, true),
            ("Подписать", Command::Proceed, app.ready()),
        ];
    }
    fn verify(&mut self, app: &App, path: &Path) {
        self.title("Проверить подпись", self.p.ink);
        self.doc(path, true, false);
        self.section("Исходный документ", Command::Original);
        let h = if app.original.is_some() { 61. } else { 44. };
        let r = rect(self.left, self.y, self.w, h);
        let edge = if self.hot(Command::Original) {
            self.p.brand
        } else {
            self.p.rule
        };
        self.layer.panel(r, 7., self.p.surface, Some(edge));
        let x = self.left + 15.;
        if let Some(p) = &app.original {
            self.layer.text(
                x,
                self.y + 12.,
                self.fonts.fit(&name(p), Strong, self.w - 30., 12),
                self.p.ink,
            );
            self.layer.text(
                x,
                self.y + 32.,
                self.fonts.fit(&folder(p), Small, self.w - 30., 25),
                self.p.sub,
            );
        } else {
            self.layer.text(
                x,
                self.y + 12.,
                self.fonts
                    .fit("Выберите исходный документ", Body, self.w - 30., 0),
                self.p.ink,
            );
        }
        self.hit(
            Command::Original,
            r,
            app.original
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_default(),
        );
        self.y += h;
        self.buttons = vec![
            ("Отмена", Command::Cancel, true),
            ("Проверить", Command::Proceed, app.ready()),
        ];
    }
    fn empty(&mut self, app: &App) {
        self.title(app.busy.unwrap_or("Выберите файл"), self.p.ink);
        if app.busy.is_some() {
            return;
        }
        self.y += 4.;
        let text = self.fonts.wrap(
            "Выберите документ для подписания или файл .sig для проверки.",
            Note,
            self.w - 38.,
        );
        let h = text.h + 61.;
        let r = rect(self.left, self.y, self.w, h);
        self.layer.panel(r, 7., self.p.pane, None);
        for i in 0..((self.w - 12.) / 5.) as usize {
            for y in [self.y, self.y + h - 1.] {
                self.layer
                    .fill(rect(self.left + 6. + 5. * i as f32, y, 3., 1.), self.p.rule);
            }
        }
        for i in 0..((h - 12.) / 5.) as usize {
            for x in [self.left, self.left + self.w - 1.] {
                self.layer
                    .fill(rect(x, self.y + 6. + 5. * i as f32, 1., 3.), self.p.rule);
            }
        }
        self.label(
            self.left + 19.,
            self.y + 19.,
            "Перетащите файл в это окно",
            Strong,
            self.p.ink,
        );
        self.layer
            .text(self.left + 19., self.y + 42., text, self.p.sub);
        self.hit(Command::Open, r, "Выбрать файл");
        self.y += h;
        self.buttons = vec![
            ("Отмена", Command::Cancel, true),
            ("Открыть файл", Command::Open, true),
        ];
    }
    fn signer(&mut self, c: &Certificate, trust: Option<&str>) {
        self.y += 12.;
        let w = self.w - 28.;
        let mut lines = vec![(self.fonts.wrap(&c.name, Label, w), self.p.ink, 0.)];
        let id = identity(c);
        if !id.is_empty() {
            lines.push((self.fonts.wrap(&id, Note, w), self.p.ink, 0.));
        }
        lines.push((self.fonts.wrap(&detail(c), Small, w), self.p.sub, 3.));
        if let Some(t) = trust {
            let color = if t.starts_with("Доверие к сертификату подтверждено")
            {
                self.p.good
            } else {
                self.p.warn
            };
            lines.push((self.fonts.wrap(t, Note, w), color, 8.));
        }
        let h = 22. + lines.iter().map(|(t, _, gap)| t.h + gap).sum::<f32>();
        self.layer
            .panel(rect(self.left, self.y, self.w, h), 7., self.p.pane, None);
        self.y += 11.;
        for (t, c, gap) in lines {
            self.y += gap;
            let height = t.h;
            self.layer.text(self.left + 14., self.y, t, c);
            self.y += height;
        }
        self.y += 11.;
    }
    fn confirm(&mut self, app: &App, replace: bool) {
        self.title("Подтвердите подписание", self.p.ink);
        if let Some(p) = &app.path {
            self.doc(p, false, false);
        }
        if let Some(c) = app.selected_cert() {
            self.signer(c, None);
        }
        if app.mismatch() {
            self.status(
                "Реквизиты сертификата не удалось подтвердить по МЧД. Проверьте подписанта.",
                self.p.warn,
            );
        }
        if replace {
            self.status(
                "Файл подписи уже существует. Заменить его после успешной проверки новой подписи?",
                self.p.warn,
            );
            if let Some(p) = &app.output {
                self.paragraph(&p.display().to_string(), Small, self.p.sub);
            }
        }
        self.buttons = vec![
            ("Назад", Command::Back, true),
            (
                if replace {
                    "Заменить"
                } else {
                    "Подписать"
                },
                Command::Confirm,
                app.ready(),
            ),
        ];
    }
    fn result(&mut self, app: &App) {
        let Some(p) = &app.path else {
            return;
        };
        if app.demo {
            self.title("Пример успешного подписания", self.p.ink);
            self.doc(p, false, true);
            if let Some(out) = &app.output {
                self.destination(out, p, false);
            }
            self.status("Это демонстрация. Файлы не создавались.", self.p.sub);
            self.buttons.push(("Вернуться", Command::Back, true));
            return;
        }
        if let Some(r) = &app.report {
            let saved = app.success.is_some();
            self.title(
                if saved {
                    "Подпись сохранена"
                } else {
                    &r.message
                },
                if r.valid { self.p.good } else { self.p.bad },
            );
            self.doc(app.original.as_ref().unwrap_or(p), false, false);
            self.destination(app.success.as_ref().unwrap_or(p), p, false);
            if saved {
                self.status(&r.message, self.p.good);
            }
            for (cert, trust) in &r.signers {
                self.signer(cert, Some(trust));
            }
            self.status(
                "Доверие к сертификату проверено на текущий момент.",
                self.p.sub,
            );
            if saved && app.mchd.is_some() {
                self.status(
                    "Для регистрации МЧД загрузите исходный XML и файл .sig на сайт ФНС.",
                    self.p.sub,
                );
            }
            self.buttons.push(("Назад", Command::Back, true));
            if saved {
                self.buttons.push((
                    if self.width < 490. {
                        "В папку"
                    } else {
                        "Показать в Проводнике"
                    },
                    Command::Reveal,
                    true,
                ));
            }
            self.buttons.push(("Закрыть", Command::Close, true));
        }
    }

    fn search(&mut self) {
        let x = self.left;
        let y = self.y;
        let r = rect(x, y, self.w, 38.);
        let focused = self.ui.focus == Some(Command::Search);
        self.hit(Command::Search, r, "");
        self.layer.panel(
            r,
            5.,
            self.p.surface,
            Some(if focused { self.p.brand } else { self.p.rule }),
        );
        self.layer
            .fill(rect(x + 3., y + 36., self.w - 6., 2.), self.p.brand);
        let empty = self.ui.editor.text.is_empty();
        let inner = self.w - if empty { 24. } else { 46. };
        self.layer.clip(rect(x + 11., y + 4., inner + 2., 30.));
        let t = self.fonts.line(&self.ui.editor.text, Body);
        let (caret, anchor) = self.ui.editor.positions(&t, inner);
        let left = x + 12.;
        if caret != anchor && focused {
            self.layer.fill(
                rect(
                    left + caret.min(anchor),
                    y + 9.,
                    (caret - anchor).abs(),
                    19.,
                ),
                blend(self.p.surface, self.p.brand, 0.28),
            );
        }
        if empty {
            self.label(
                left,
                y + 9.,
                "Например, Маяк или AF01",
                Body,
                blend(self.p.ink, self.p.surface, 0.42),
            );
        } else {
            self.layer
                .text(left - self.ui.editor.offset, y + 9., t, self.p.ink);
        }
        if self.ui.caret && focused && caret == anchor {
            self.layer
                .fill(rect(left + caret, y + 9., 1., 19.), self.p.ink);
        }
        self.layer.unclip();
        if !empty {
            let cx = x + self.w - 17.;
            self.cross(cx, y + 19., 4., self.p.brand);
            self.hit(
                Command::Clear,
                rect(cx - 11., y + 5., 23., 28.),
                "Очистить поиск",
            );
        }
        self.y += 48.;
    }
    fn picker(&mut self, app: &App) {
        self.title("Выбрать сертификат", self.p.ink);
        self.paragraph(
            "Поиск по ФИО, организации, ИНН или серийному номеру",
            Note,
            self.p.sub,
        );
        self.y += 7.;
        self.search();
        let results = app
            .certs
            .iter()
            .enumerate()
            .filter(|(_, c)| c.matches_query(&self.ui.editor.text))
            .collect::<Vec<_>>();
        let count = if app.loading {
            "Обновляем список…".into()
        } else if app.certs.is_empty() {
            "Сертификаты не найдены. Подключите носитель и обновите список.".into()
        } else if results.is_empty() {
            "Совпадений нет. Измените запрос или очистите строку поиска.".into()
        } else {
            format!("Найдено {} из {}", results.len(), app.certs.len())
        };
        if !app.demo && !app.loading {
            self.link("Обновить", Command::Refresh, self.y);
        }
        let text = self
            .fonts
            .wrap(&count, Note, self.w - if app.demo { 0. } else { 82. });
        let h = text.h;
        self.layer.text(self.left, self.y, text, self.p.sub);
        self.y += h + 1.;
        if !app.error.is_empty() {
            self.layer.text(
                self.left,
                self.y,
                self.fonts.fit(&app.error, Note, self.w, 0),
                self.p.bad,
            );
            self.y += 22.;
        }
        let top = self.y;
        self.page.fixed = std::mem::take(&mut self.layer);
        self.page.clip.y = top;
        let list_h = (self.max_h - top - 74.).clamp(50., 306.);
        let count = results.len();
        // Keep the search and the bottom actions stable while filtering.
        for (i, c) in results {
            self.y += 6.;
            let reason = app.reason(i, c);
            let enabled = app.eligible(c) && !app.loading;
            let active = self.ui.draft == Some(i);
            let cmd = Command::Radio(i);
            let x = self.left;
            let y = self.y;
            let lines = self.w - 48.;
            let title = self.fonts.wrap(
                if c.name.is_empty() {
                    "Без имени"
                } else {
                    &c.name
                },
                Strong,
                lines,
            );
            let who = self.fonts.wrap(&identity(c), Note, lines);
            let detail = self.fonts.wrap(&detail(c), Small, lines);
            let note = self.fonts.wrap(reason, Tiny, lines);
            let h =
                (20. + title.h + who.h + detail.h + if reason.is_empty() { 0. } else { note.h })
                    .round();
            let r = rect(x, y, self.w, h);
            let edge = if active || (enabled && self.hot(cmd)) {
                self.p.brand
            } else {
                self.p.rule
            };
            self.layer.panel(
                r,
                6.,
                if active { self.p.pane } else { self.p.surface },
                Some(edge),
            );
            let cy = y + (h / 2.).round();
            let circle = if active {
                self.p.brand
            } else if enabled {
                blend(self.p.ink, self.p.surface, 0.45)
            } else {
                self.p.rule
            };
            self.layer.panel(
                rect(x + 10., cy - 8., 16., 16.),
                8.,
                self.p.surface,
                Some(circle),
            );
            if active {
                self.layer
                    .panel(rect(x + 13., cy - 5., 10., 10.), 5., self.p.brand, None);
            }
            let mut ty = y + 10.;
            for (t, color) in [(title, self.p.ink), (who, self.p.sub), (detail, self.p.sub)] {
                let h = t.h;
                self.layer.text(x + 38., ty.round(), t, color);
                ty += h;
            }
            if !reason.is_empty() {
                self.layer.text(x + 38., ty.round(), note, self.p.sub);
            }
            if enabled {
                self.hit(cmd, r, "");
            }
            self.y += h;
        }
        if count > 0 {
            self.y += 6.;
        }
        let height = if app.certs.len() < 3 {
            list_h.min(self.y - top)
        } else {
            list_h
        };
        self.page.height = (top + height + 74.).ceil().min(self.max_h);
        self.page.max_scroll = (self.y - top - height).max(0.);
        self.buttons = vec![
            ("Назад", Command::Back, true),
            ("Выбрать", Command::Apply, self.ui.can_apply(app)),
        ];
    }
    fn cross(&mut self, x: f32, y: f32, r: f32, c: Color) {
        self.layer.line((x - r, y - r), (x + r, y + r), 1., c);
        self.layer.line((x - r, y + r), (x + r, y - r), 1., c);
    }
    fn bar(&mut self, app: &App) {
        let w = self.width;
        self.layer
            .panel(rect(0., 0., w, 63.), 11., self.p.pane, None);
        self.layer.fill(rect(0., 40., w, 1.), self.p.rule);
        self.layer.fill(rect(0., 41., w, 23.), self.p.surface);
        self.layer.path(
            &[
                (29.5, 13.4),
                (23.1, 16.3),
                (23.2, 20.3),
                (23.9, 22.9),
                (25.8, 25.2),
                (29.5, 27.5),
                (33., 25.4),
                (35.2, 22.8),
                (35.9, 20.3),
                (35.9, 16.3),
                (29.5, 13.4),
            ],
            1.27,
            self.p.brand,
        );
        self.layer.path(
            &[(26.6, 20.5), (28.8, 22.7), (33., 17.9)],
            1.3,
            self.p.brand,
        );
        self.label(48., 12., "Электронная подпись", Tiny, self.p.sub);
        if app.demo {
            let t = self.fonts.line("Демонстрация", Tiny);
            self.layer.text(w - 93. - t.w, 12., t, self.p.sub);
        }
        self.hit(Command::Drag, rect(0., 0., w - 81., 40.), "");
        let min = rect(w - 81., 1., 40., 39.);
        if self.hot(Command::Minimize) {
            self.layer.fill(min, self.p.hover);
        }
        self.hit(Command::Minimize, min, "Свернуть");
        self.layer.fill(rect(w - 66., 21., 10., 1.), self.p.sub);
        let close = rect(w - 41., 1., 40., 39.);
        if app.busy.is_none() {
            if self.hot(Command::Close) {
                self.layer.panel(close, 9., 0xc42b1c, None);
            }
            self.hit(Command::Close, close, "Закрыть");
        }
        self.cross(
            w - 21.,
            21.,
            5.,
            if self.hot(Command::Close) {
                0xffffff
            } else {
                self.p.sub
            },
        );
    }
    fn footer(&mut self, app: &App) {
        let w = self.width;
        let y = self.page.height - 62.;
        self.layer
            .panel(rect(0., y, w, 62.), 11., self.p.pane, None);
        self.layer.fill(rect(0., y, w, 20.), self.p.pane);
        self.layer.fill(rect(0., y, w, 1.), self.p.rule);
        if let Some(text) = app.busy {
            self.label(self.left + 24., y + 22., text, Note, self.p.sub);
            for i in 0..10 {
                let a = (i + self.ui.spinner) as f32 * std::f32::consts::TAU / 10.;
                let c = blend(self.p.brand, self.p.pane, i as f32 / 11.);
                self.layer.panel(
                    rect(
                        self.left + 7. + 7. * a.cos(),
                        y + 30. + 7. * a.sin(),
                        3.,
                        3.,
                    ),
                    1.5,
                    c,
                    None,
                );
            }
            return;
        }
        let mut x = w - 22.;
        let narrow = self.width < 465.;
        for (idx, (s, cmd, enabled)) in std::mem::take(&mut self.buttons)
            .into_iter()
            .rev()
            .enumerate()
        {
            let text = self.fonts.line(s, Medium);
            let button_w = match (s, narrow) {
                ("Подписать", false) => 121.,
                ("Отмена", false) => 100.,
                ("Назад", false) => 89.,
                ("Выбрать", false) => 107.,
                ("Проверить", false) => 123.,
                ("Открыть файл", false) => 147.,
                ("Закрыть", false) => 105.,
                ("Заменить", false) => 115.,
                _ => text.w + if narrow { 24. } else { 50. },
            };
            x -= button_w;
            let r = rect(x, y + 14., button_w, 34.);
            let mut bg = if idx == 0 {
                self.p.brand
            } else {
                self.p.surface
            };
            let mut ink = if idx == 0 {
                self.p.on_brand
            } else {
                self.p.ink
            };
            if enabled {
                self.hit(cmd, r, "");
                if self.hot(cmd) {
                    bg = blend(
                        bg,
                        0,
                        if self.ui.pressed == Some(cmd) {
                            0.15
                        } else {
                            0.07
                        },
                    );
                }
            } else {
                bg = blend(bg, self.p.pane, 0.52);
                ink = blend(ink, self.p.pane, 0.52);
            }
            self.layer
                .panel(r, 6., bg, if idx == 0 { None } else { Some(self.p.rule) });
            self.layer
                .text((x + (button_w - text.w) / 2.).round(), y + 22., text, ink);
            x -= 10.;
        }
    }
    fn finish(mut self, app: &App) -> Page {
        let picker = app.screen == Screen::Picker;
        if !picker {
            self.page.clip.y = 41.;
            let desired = (self.y + if self.short { 75. } else { 82. }).ceil();
            self.page.height = desired.min(self.max_h).max(190.);
            self.page.max_scroll = (desired - self.page.height).max(0.);
        }
        let height = self.page.height;
        self.page.clip.w = self.width;
        self.page.clip.h = (height - self.page.clip.y - if picker { 74. } else { 62. }).max(0.);
        let clip = self.page.clip;
        self.page.background = self.p.surface;
        self.page.content = std::mem::take(&mut self.layer);
        if app.busy.is_some() {
            self.page.hits.clear();
        }
        for hit in &mut self.page.hits {
            hit.scrolls = !picker || matches!(hit.cmd, Command::Radio(_));
            if self.ui.reveal
                && hit.scrolls
                && (self.ui.focus == Some(hit.cmd)
                    || (self.ui.focus == Some(Command::Search)
                        && matches!(hit.cmd,Command::Radio(i) if Some(i)==self.ui.draft)))
            {
                let top = hit.bounds.y - clip.y;
                let bottom = top + hit.bounds.h;
                if top < self.ui.scroll {
                    self.ui.scroll = top;
                }
                if bottom > self.ui.scroll + clip.h {
                    self.ui.scroll = bottom - clip.h;
                }
            }
        }
        self.ui.reveal = false;
        self.ui.scroll = self.ui.scroll.clamp(0., self.page.max_scroll);
        self.page.scroll = self.ui.scroll;
        for hit in &mut self.page.hits {
            if hit.scrolls {
                hit.bounds.y -= self.ui.scroll;
            }
        }
        self.bar(app);
        self.layer.append(std::mem::take(&mut self.page.fixed));
        self.footer(app);
        self.page.fixed = std::mem::take(&mut self.layer);
        self.layer
            .border(rect(0., 0., self.width, height), 11., self.p.rule);
        if self.page.max_scroll > 0. {
            let thumb = (clip.h * clip.h / (clip.h + self.page.max_scroll)).max(18.);
            let y = clip.y + (clip.h - thumb) * self.ui.scroll / self.page.max_scroll;
            self.layer
                .panel(rect(self.width - 8., y, 5., thumb), 2.5, self.p.rule, None);
            self.hit(
                Command::Scroll,
                rect(self.width - 13., clip.y, 12., clip.h),
                "",
            );
        }
        if let Some(cmd) = self.ui.focus
            && !matches!(cmd, Command::Search | Command::Radio(_))
            && let Some(r) = self.page.bounds(cmd)
        {
            self.layer.border(
                r.inset(if r.h >= 34. { 2. } else { -1. }),
                5.,
                if matches!(cmd, Command::Proceed | Command::Apply | Command::Confirm) {
                    self.p.on_brand
                } else {
                    self.p.brand
                },
            );
        }
        if self.ui.tooltip
            && let Some(h) = self
                .page
                .hits
                .iter()
                .find(|h| Some(h.cmd) == self.ui.hover && !h.tip.is_empty())
        {
            let t = self.fonts.wrap(&h.tip, Note, self.width - 56.);
            let x = (h.bounds.x + 8.).min(self.width - t.w - 28.).max(7.);
            let below = h.bounds.y + h.bounds.h + 6.;
            let y = if below + t.h + 19. > height {
                (h.bounds.y - t.h - 18.).max(5.)
            } else {
                below
            };
            self.layer
                .panel(rect(x, y, t.w + 20., t.h + 12.), 5., self.p.ink, None);
            self.layer.text(x + 10., y + 6., t, self.p.surface);
        }
        self.page.overlay = self.layer;
        self.page
    }
}
