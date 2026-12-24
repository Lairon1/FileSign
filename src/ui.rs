use crate::{
    crypto,
    model::{self, Certificate, Mchd},
};
use eframe::egui::{self, Color32, RichText};
use std::{
    path::PathBuf,
    sync::mpsc::{self, Receiver, Sender},
};
enum Job {
    Certificates(anyhow::Result<Vec<Certificate>>),
    Loaded(PathBuf, anyhow::Result<Vec<u8>>),
    Done(anyhow::Result<crypto::Verification>, Option<PathBuf>),
}
#[derive(PartialEq, Clone, Copy)]
enum Mode {
    Sign,
    Verify,
}
pub struct App {
    tx: Sender<Job>,
    rx: Receiver<Job>,
    mode: Mode,
    path: Option<PathBuf>,
    data: Vec<u8>,
    mchd: Option<Mchd>,
    notice: String,
    certs: Vec<Certificate>,
    selected: Option<usize>,
    auto: bool,
    query: String,
    picker: bool,
    draft: Option<usize>,
    busy: bool,
    loading_certs: bool,
    report: Option<crypto::Verification>,
    output: Option<PathBuf>,
    original: Option<PathBuf>,
    confirm: bool,
    error: String,
    success: Option<PathBuf>,
    demo: bool,
}
const BLUE: Color32 = Color32::from_rgb(12, 92, 190);
const MUTED: Color32 = Color32::from_rgb(91, 106, 127);
impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, path: Option<PathBuf>, demo: bool) -> Self {
        let ctx = &cc.egui_ctx;
        ctx.set_theme(egui::ThemePreference::Light);
        ctx.set_visuals(egui::Visuals::light());
        let mut fonts = egui::FontDefinitions::default();
        if let Ok(data) = std::fs::read("C:/Windows/Fonts/segoeui.ttf") {
            fonts
                .font_data
                .insert("segoe".into(), egui::FontData::from_owned(data).into());
            fonts
                .families
                .get_mut(&egui::FontFamily::Proportional)
                .unwrap()
                .insert(0, "segoe".into());
        }
        ctx.set_fonts(fonts);
        ctx.style_mut_of(egui::Theme::Light, |s| {
            s.spacing.item_spacing = egui::vec2(10., 10.);
            s.spacing.button_padding = egui::vec2(16., 9.);
            s.spacing.interact_size.y = 34.;
            for widget in [
                &mut s.visuals.widgets.inactive,
                &mut s.visuals.widgets.hovered,
                &mut s.visuals.widgets.active,
            ] {
                widget.corner_radius = egui::CornerRadius::same(6);
            }
            s.visuals.widgets.inactive.bg_fill = Color32::WHITE;
            s.visuals.widgets.inactive.weak_bg_fill = Color32::WHITE;
            s.visuals.widgets.inactive.bg_stroke =
                egui::Stroke::new(1.0_f32, Color32::from_rgb(214, 223, 236));
            s.visuals.widgets.hovered.bg_fill = Color32::from_rgb(235, 242, 252);
            s.visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(235, 242, 252);
            s.visuals.selection.bg_fill = BLUE;
            s.text_styles
                .insert(egui::TextStyle::Body, egui::FontId::proportional(16.));
            s.text_styles
                .insert(egui::TextStyle::Button, egui::FontId::proportional(15.));
            s.text_styles
                .insert(egui::TextStyle::Heading, egui::FontId::proportional(27.));
        });
        let (tx, rx) = mpsc::channel();
        let mut app = Self {
            tx,
            rx,
            mode: Mode::Sign,
            path: None,
            data: vec![],
            mchd: None,
            notice: String::new(),
            certs: vec![],
            selected: None,
            auto: false,
            query: String::new(),
            picker: false,
            draft: None,
            busy: false,
            loading_certs: false,
            report: None,
            output: None,
            original: None,
            confirm: false,
            error: String::new(),
            success: None,
            demo,
        };
        if demo {
            app.certs = vec![Certificate {
                name: "Иванов Алексей Сергеевич".into(),
                org: "ООО «Маяк»".into(),
                inn: "7700000000".into(),
                snils: "00100200345".into(),
                ogrn: "1000000000000".into(),
                from: 1797292800,
                until: 1820966400,
                has_key: true,
                serial: "AF01".into(),
                ..Default::default()
            }];
            app.selected = Some(0);
            app.auto = true;
            app.path = Some("Документы/ON_EMCHD_20261224_…a2d4.xml".into());
            app.output = Some("Документы/ON_EMCHD_20261224_…a2d4.sig".into());
            app.mchd = Some(Mchd {
                issuer: "ООО «Маяк»".into(),
                representatives: vec!["Соколова Анна Олеговна".into()],
                issued: "24.12.2026".into(),
                until: "23.12.2027".into(),
                manual_reason: None,
                inn: "7700000000".into(),
                ogrn: "1000000000000".into(),
                snils: "00100200345".into(),
                personal_inn: "".into(),
                ogrnip: "".into(),
            });
        } else {
            app.refresh(ctx);
            if let Some(p) = path {
                app.load(p, ctx)
            }
        }
        app
    }
    fn refresh(&mut self, ctx: &egui::Context) {
        if self.loading_certs || self.demo {
            return;
        }
        self.loading_certs = true;
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(Job::Certificates(crypto::certificates()));
            ctx.request_repaint();
        });
    }
    fn auto_pick(&mut self) {
        self.selected = self
            .mchd
            .as_ref()
            .and_then(|m| model::auto_select(m, &self.certs));
        self.auto = self.selected.is_some();
    }
    fn load(&mut self, path: PathBuf, ctx: &egui::Context) {
        if self.busy {
            return;
        }
        self.error.clear();
        self.report = None;
        self.success = None;
        self.busy = true;
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let r = crypto::read_file(&path);
            let _ = tx.send(Job::Loaded(path, r));
            ctx.request_repaint();
        });
    }
    fn choose(&mut self, ctx: &egui::Context) {
        if let Some(p) = rfd::FileDialog::new()
            .set_title("Выберите документ или файл подписи")
            .pick_file()
        {
            self.load(p, ctx)
        }
    }
    fn poll(&mut self) {
        while let Ok(job) = self.rx.try_recv() {
            match job {
                Job::Certificates(r) => {
                    self.loading_certs = false;
                    match r {
                        Ok(cs) => {
                            self.certs = cs;
                            self.auto_pick()
                        }
                        Err(e) => self.error = format!("Не удалось прочитать сертификаты. {e}"),
                    }
                }
                Job::Loaded(p, r) => {
                    self.busy = false;
                    self.mchd = None;
                    self.notice.clear();
                    match r {
                        Ok(bytes) => {
                            self.mode =
                                if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("sig")) {
                                    Mode::Verify
                                } else {
                                    Mode::Sign
                                };
                            if self.mode == Mode::Sign {
                                self.output = model::signature_path(&p).ok();
                                if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("xml")) {
                                    match model::parse_mchd(&bytes) {
                                        Ok(m) => self.mchd = m,
                                        Err(e) => {
                                            self.notice = format!("Предпросмотр недоступен. {e}")
                                        }
                                    }
                                }
                            } else {
                                let originals = model::originals(&p);
                                self.original = if originals.len() == 1 {
                                    originals.first().cloned()
                                } else {
                                    None
                                };
                                self.notice = if originals.len() > 1 {
                                    "Найдено несколько документов. Укажите исходный файл.".into()
                                } else {
                                    String::new()
                                };
                            }
                            self.path = Some(p);
                            self.data = bytes;
                            self.auto_pick();
                        }
                        Err(e) => self.error = format!("Не удалось открыть файл. {e}"),
                    }
                }
                Job::Done(r, path) => {
                    self.busy = false;
                    match r {
                        Ok(result) => {
                            self.report = Some(result);
                            self.success = path
                        }
                        Err(e) => self.error = format!("{e:#}"),
                    }
                }
            }
        }
    }
    fn verify(&mut self, ctx: &egui::Context) {
        let Some(p) = self.original.clone() else {
            return;
        };
        let sig = self.data.clone();
        self.busy = true;
        self.error.clear();
        self.report = None;
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let r = crypto::read_file(&p).and_then(|d| crypto::verify(&d, &sig));
            let _ = tx.send(Job::Done(r, None));
            ctx.request_repaint();
        });
    }
    fn sign(&mut self, ctx: &egui::Context, overwrite: bool) {
        let (Some(input), Some(output), Some(index)) =
            (self.path.clone(), self.output.clone(), self.selected)
        else {
            return;
        };
        if self.demo {
            self.notice = "Это демонстрация интерфейса. Файлы не создаются.".into();
            return;
        }
        let cert = self.certs[index].clone();
        let data = self.data.clone();
        self.busy = true;
        self.error.clear();
        self.report = None;
        self.success = None;
        self.confirm = false;
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let r = crypto::sign(&input, &output, &data, &cert, overwrite);
            let _ = tx.send(Job::Done(r, Some(output)));
            ctx.request_repaint();
        });
    }
    fn certificate_picker(&mut self, ctx: &egui::Context) {
        if !self.picker {
            return;
        }
        let mut opened = true;
        let mut accept = false;
        let mut cancel = false;
        egui::Window::new("Выбрать сертификат").open(&mut opened).collapsible(false).resizable(true).default_width(650.)
            .frame(egui::Frame::window(&ctx.style()).fill(Color32::WHITE).inner_margin(18.).corner_radius(10)).show(ctx,|ui|{
            ui.label(RichText::new("ФИО, организация, ИНН или серийный номер").color(MUTED));
            ui.add(egui::TextEdit::singleline(&mut self.query).desired_width(f32::INFINITY).hint_text("Например, Маяк Иванов"));
            let count=self.certs.iter().filter(|c|c.matches_query(&self.query)).count();
            ui.label(format!("Найдено {count} из {}",self.certs.len()));
            egui::ScrollArea::vertical().max_height(350.).show(ui,|ui|{
                for(i,c)in self.certs.iter().enumerate().filter(|(_,c)|c.matches_query(&self.query)){
                    egui::Frame::group(ui.style()).show(ui,|ui|{
                        let matches=self.mchd.as_ref().is_some_and(|m|m.matches(c));
                        ui.add_enabled_ui(c.eligible(),|ui|{
                            ui.radio_value(&mut self.draft,Some(i),RichText::new(&c.name).strong());
                        });
                        ui.label(format!("{}   ИНН {}",c.org,if c.inn.is_empty(){&c.personal_inn}else{&c.inn}));
                        ui.label(RichText::new(format!("{} · № {}",c.period(),c.serial)).size(13.).color(MUTED));
                        if !c.eligible(){ui.colored_label(MUTED,c.unavailable.as_deref().unwrap_or("Недоступен для подписания — проверьте срок и наличие закрытого ключа"));}
                        else if matches{ui.colored_label(BLUE,"Реквизиты соответствуют МЧД");}
                        else if self.mchd.is_some(){ui.colored_label(Color32::from_rgb(162,100,20),"Реквизиты отличаются от МЧД");}
                    });
                }
                if count==0{ui.label("Совпадений нет. Измените запрос или очистите строку.");}
            });
            ui.separator();ui.horizontal(|ui|{
                if ui.button("Назад").clicked(){cancel=true}
                let ready=self.draft.is_some_and(|i|self.certs[i].eligible()&&self.certs[i].matches_query(&self.query));
                if ui.add_enabled(ready,egui::Button::new(RichText::new("Выбрать").color(Color32::WHITE)).fill(BLUE).stroke(egui::Stroke::NONE)).clicked(){accept=true}
            });
        });
        if accept {
            self.selected = self.draft;
            self.auto = false;
            self.picker = false
        }
        if cancel || !opened || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.picker = false
        }
    }
}
fn caption(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).size(13.).color(MUTED));
}
impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.poll();
        if self.busy && ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.notice =
                "Дождитесь завершения операции. Ввод PIN можно отменить в окне КриптоПро.".into();
        }
        let dropped = ctx.input(|i| i.raw.dropped_files.first().and_then(|f| f.path.clone()));
        if let Some(p) = dropped {
            self.load(p, ctx)
        }
        egui::CentralPanel::default().frame(egui::Frame::new().fill(Color32::from_rgb(247,249,252)).inner_margin(28.)).show(ctx,|ui|{
            ui.horizontal(|ui|{
                ui.label(RichText::new("F").size(23.).strong().color(BLUE));
                ui.label(RichText::new("FileSign").size(21.).strong());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui|{
                    ui.label(RichText::new(if self.demo{"Демонстрация"}else{"КриптоПро · 0.1.0"}).size(13.).color(MUTED));
                });
            });
            ui.add_space(13.);
            ui.heading(if self.mode==Mode::Verify{"Проверить подпись"}else if self.mchd.is_some(){"Подписать доверенность"}else{"Подписать файл"});
            ui.add_space(8.);
            egui::ScrollArea::vertical().auto_shrink([false,false]).show(ui,|ui|{
                ui.add_enabled_ui(!self.busy,|ui|{
                    egui::Frame::new().fill(Color32::WHITE).inner_margin(18.).corner_radius(10).stroke(egui::Stroke::new(1.0_f32,Color32::from_rgb(223,230,240))).show(ui,|ui|{
                        caption(ui,if self.mode==Mode::Verify{"Файл подписи"}else{"Исходный документ"});
                        ui.horizontal_wrapped(|ui|{
                            ui.label(RichText::new(self.path.as_ref().and_then(|p|p.file_name()).map(|s|s.to_string_lossy()).unwrap_or("Файл не выбран".into())).strong());
                            if ui.button("Открыть файл…").clicked(){self.choose(ctx)}
                        });
                        if let Some(p)=&self.path{ui.label(RichText::new(p.display().to_string()).size(12.).color(MUTED));}
                        if self.path.is_none(){ui.label("Выберите или перетащите документ. Для проверки выберите .sig.");}
                        if let Some(m)=&self.mchd{
                            ui.separator();
                            egui::Grid::new("mchd").num_columns(2).spacing([20.,8.]).show(ui,|ui|{
                                caption(ui,"Доверитель");ui.label(&m.issuer);ui.end_row();
                                caption(ui,"Представитель");ui.label(m.representatives.join(" · "));ui.end_row();
                                caption(ui,"Срок МЧД");ui.label(if m.issued.is_empty()||m.until.is_empty(){"Не удалось определить срок действия".into()}else{format!("{} — {}",m.issued,m.until)});ui.end_row();
                            });
                            if let Some(r)=&m.manual_reason{ui.label(RichText::new(r).color(MUTED));}
                        }
                        if self.mode==Mode::Sign{
                            ui.add_space(10.);ui.horizontal(|ui|{
                                caption(ui,"Сертификат подписанта");
                                if ui.button("Изменить / поиск").clicked(){self.query.clear();self.draft=self.selected;self.picker=true}
                                if ui.small_button("Обновить").clicked(){self.refresh(ctx)}
                            });
                            if let Some(c)=self.selected.and_then(|i|self.certs.get(i)){
                                ui.label(RichText::new(&c.name).strong());
                                ui.label(format!("{}   ИНН {}",c.org,if c.inn.is_empty(){&c.personal_inn}else{&c.inn}));
                                caption(ui,&format!("{} · № {}",c.period(),c.serial));
                                if self.auto{ui.colored_label(BLUE,"Выбран по реквизитам МЧД · самый новый подходящий выпуск");}
                                else if self.mchd.as_ref().is_some_and(|m|!m.matches(c)){ui.colored_label(Color32::from_rgb(162,100,20),"Сверьте реквизиты. Сертификат выбран вручную.");}
                            }else{ui.label(if self.loading_certs{"Загружаем сертификаты…"}else{"Выберите сертификат через поиск."});}
                            ui.add_space(12.);
                            caption(ui,"Файл подписи");
                            if let Some(p)=&self.output{ui.label(p.display().to_string());}
                            if ui.small_button("Сохранить в другое место…").clicked()
                                && let Some(p)=rfd::FileDialog::new().set_file_name(self.output.as_ref().and_then(|p|p.file_name()).unwrap_or_default().to_string_lossy()).save_file(){
                                self.output=Some(p);
                            }
                        }else{
                            ui.separator();caption(ui,"Исходный документ");
                            if let Some(p)=&self.original{ui.label(p.display().to_string());}else{ui.label("Укажите файл, для которого создана подпись.");}
                            if ui.button("Выбрать исходный файл…").clicked() && let Some(p)=rfd::FileDialog::new().pick_file(){self.original=Some(p);self.report=None}
                        }
                    });
                    if !self.notice.is_empty(){ui.label(RichText::new(&self.notice).color(MUTED));}
                    if !self.error.is_empty(){ui.colored_label(Color32::from_rgb(174,35,48),&self.error);}
                    ui.add_space(5.);
                    ui.horizontal(|ui|{
                        if self.mode==Mode::Sign{
                            let enabled=self.path.is_some()&&self.selected.is_some_and(|i|self.certs[i].eligible());
                            if ui.add_enabled(enabled,egui::Button::new(RichText::new("Подписать").color(Color32::WHITE)).fill(BLUE).min_size(egui::vec2(145.,42.))).clicked(){
                                let mismatch=self.selected.is_some_and(|i|self.mchd.as_ref().is_some_and(|m|!m.matches(&self.certs[i])));
                                if self.output.as_ref().is_some_and(|p|p.exists())||mismatch{self.confirm=true}else{self.sign(ctx,false)}
                            }
                        }else if ui.add_enabled(self.original.is_some(),egui::Button::new(RichText::new("Проверить").color(Color32::WHITE)).fill(BLUE).min_size(egui::vec2(145.,42.))).clicked(){self.verify(ctx)}
                        if ui.button("Закрыть").clicked(){ctx.send_viewport_cmd(egui::ViewportCommand::Close)}
                    });
                });
                if self.busy{ui.horizontal(|ui|{ui.spinner();ui.label("Выполняется операция. При запросе КриптоПро введите PIN или отмените запрос.");});}
                if let Some(r)=&self.report{
                    ui.separator();ui.label(RichText::new(&r.message).strong().color(if r.valid{Color32::from_rgb(20,115,75)}else{Color32::from_rgb(174,35,48)}));
                    for(c,trust)in &r.signers{ui.label(format!("{} · {}",c.name,c.org));ui.label(trust);}
                    if let Some(p)=&self.success{
                        ui.label(format!("Подпись сохранена\n{}",p.display()));
                        if ui.button("Показать в Проводнике").clicked(){let _=std::process::Command::new("explorer.exe").arg(format!("/select,{}",p.display())).spawn();}
                        ui.label("Для регистрации МЧД загрузите исходный XML и .sig на сайт ФНС.");
                    }
                    caption(ui,"Проверка сертификата относится к текущему моменту. Статус регистрации МЧД проверяется в реестре ФНС.");
                }
            });
        });
        self.certificate_picker(ctx);
        if self.confirm {
            egui::Window::new("Подтверждение подписи").collapsible(false).resizable(false).show(ctx,|ui|{
                if self.output.as_ref().is_some_and(|p|p.exists()){ui.label("Файл подписи уже существует. Заменить после успешной проверки новой подписи?");}
                if self.selected.is_some_and(|i|self.mchd.as_ref().is_some_and(|m|!m.matches(&self.certs[i]))){ui.label("Сертификат выбран вручную. Реквизиты не совпадают с автоматическим подбором по МЧД. Проверьте подписанта.");}
                ui.horizontal(|ui|{
                    if ui.button("Назад").clicked(){self.confirm=false}
                    if ui.button("Подписать").clicked(){self.sign(ctx,true)}
                });
            });
        }
    }
}
