use super::{
    draw::{Canvas, Fonts},
    layout::Interaction,
    *,
};
use tao::keyboard::{KeyCode, ModifiersState};
use windows::Win32::Graphics::Gdi::*;

#[test]
fn picker_commits_only_a_visible_available_choice() {
    let mut app = App::example();
    app.screen = Screen::Picker;
    let mut ui = Interaction::default();
    ui.enter(&app);
    ui.editor.insert("маяк иванов");
    assert!(ui.can_apply(&app));
    ui.editor = Default::default();
    ui.editor.insert("B207");
    assert!(!ui.can_apply(&app));
    app.apply(0, "B207");
    app.apply(2, "");
    app.apply(100, "");
    assert_eq!(app.selected, Some(0));
    assert!(app.auto && app.screen == Screen::Picker);
    ui.draft = Some(1);
    assert!(ui.can_apply(&app));
    app.apply(1, &ui.editor.text);
    assert_eq!(app.selected, Some(1));
    assert!(!app.auto && app.screen == Screen::Form);
    assert_eq!(
        model::date(app.selected_cert().unwrap().until),
        "01.03.2027"
    );
}

#[test]
fn editor_respects_utf8_boundaries() {
    let mut e = editor::Editor::default();
    let m = ModifiersState::default();
    e.insert("Маяк🖋");
    e.key(KeyCode::Backspace, m, None);
    e.key(KeyCode::Home, m, None);
    e.key(KeyCode::Delete, m, None);
    e.key(KeyCode::KeyM, m, Some("м"));
    assert_eq!(e.text, "маяк");
    e.insert("\n\r");
    assert_eq!(e.text, "маяк");
}

#[test]
fn verify_requires_original_and_busy_prevents_another_operation() {
    let mut app = App {
        path: Some("document.SIG".into()),
        ..Default::default()
    };
    assert!(app.verify_mode());
    assert!(!app.ready());
    app.original = Some("document.xml".into());
    assert!(app.ready());
    app.busy = Some("Проверяем подпись…");
    assert!(!app.ready());
}

#[test]
fn picker_can_scroll_to_a_long_list_without_covering_footer() {
    let mut app = App::example();
    app.screen = Screen::Picker;
    app.certs = vec![app.certs[0].clone(); 40];
    app.selected = Some(39);
    let mut ui = Interaction::default();
    ui.enter(&app);
    let fonts = Fonts::new(1.).unwrap();
    let page = layout::build(&app, &mut ui, &fonts, 555., 470., false);
    assert!(page.scroll > 0.);
    let r = page.bounds(Command::Radio(39)).unwrap();
    assert_eq!(page.hit(r.x + 1., r.y + 10.), Some(Command::Radio(39)));
    let b = page.bounds(Command::Apply).unwrap();
    assert_eq!(page.hit(b.x + 5., b.y + 3.), Some(Command::Apply));
    assert!(b.y + b.h <= page.height);
}

// Build both the native window and this capture from the very same page.
// The bitmap never reads the desktop or personal certificates.
fn capture(name: &str, app: &App, scale: f32, dark: bool, max_h: f32) -> layout::Page {
    let mut ui = Interaction::default();
    ui.enter(app);
    let fonts = Fonts::new(scale).unwrap();
    let page = layout::build(app, &mut ui, &fonts, 555., max_h, dark);
    let width = (555. * scale).round() as u32;
    let height = (page.height * scale).round() as u32;
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width as i32,
            biHeight: -(height as i32),
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut raw = std::ptr::null_mut();
    let mut data = unsafe {
        let dc = CreateCompatibleDC(None);
        let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut raw, None, 0).unwrap();
        let old = SelectObject(dc, bitmap);
        Canvas::new()
            .unwrap()
            .render(dc, (width, height), scale, &page)
            .unwrap();
        let _ = GdiFlush();
        let pixels =
            std::slice::from_raw_parts(raw.cast::<u8>(), (width * height * 4) as usize).to_vec();
        SelectObject(dc, old);
        let _ = DeleteObject(bitmap);
        let _ = DeleteDC(dc);
        pixels
    };
    for (i, px) in data.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        px.swap(0, 2);
        // Same eleven-pixel rounding as the native window region.
        let x = (i as u32 % width) as f32 + 0.5;
        let y = (i as u32 / width) as f32 + 0.5;
        let radius = 11. * scale;
        let dx = (radius - x.min(width as f32 - x)).max(0.);
        let dy = (radius - y.min(height as f32 - y)).max(0.);
        px[3] = ((radius + 0.5 - dx.hypot(dy)).clamp(0., 1.) * 255.) as u8;
    }
    std::fs::create_dir_all("work/native").unwrap();
    let file = std::fs::File::create(format!("work/native/{name}.png")).unwrap();
    let mut encoder = png::Encoder::new(file, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .unwrap()
        .write_image_data(&data)
        .unwrap();
    println!("{name}: {width} x {height}");
    page
}

#[test]
fn native_preview() {
    let mut app = App::example();
    let sign = capture("sign", &app, 1., false, 570.);
    assert_eq!(sign.hit(462., 460.), Some(Command::Proceed));
    assert_eq!(sign.hit(489., 276.), Some(Command::Pick));
    let _ = capture("dark", &app, 1.5, true, 465.);
    let _ = capture("zoom", &app, 1.25, false, 570.);
    app.screen = Screen::Picker;
    let picker = capture("picker", &app, 1., false, 570.);
    assert_eq!(picker.hit(62., 330.), Some(Command::Radio(1)));
    assert_eq!(picker.hit(62., 433.), None);
    app.screen = Screen::Form;
    app.demo = false;
    app.certs[0].from = 0;
    app.certs[0].until = 4102444800;
    let name = format!(
        r"C:\Доверенности\ООО Маяк\ON_EMCHD_{}_20261224_52799477-833a-4186-a52b-76c091a3407c.xml",
        "0123456789".repeat(10)
    );
    app.path = Some(name.into());
    app.output = app.path.as_ref().map(|p| p.with_extension("sig"));
    app.mchd.as_mut().unwrap().issuer = "ООО «Маяк» <текст> & партнёры".into();
    capture("long", &app, 1., false, 570.);
    app.screen = Screen::Confirm { replace: true };
    capture("confirm", &app, 1., false, 570.);
    app.screen = Screen::Form;
    app.original = app.path.take();
    app.path = app.output.take();
    app.mchd = None;
    app.selected = None;
    capture("verify", &app, 1., false, 570.);
    app.screen = Screen::Result;
    app.report = Some(Verification {
        message: "Подпись соответствует файлу".into(),
        valid: true,
        signers: vec![(
            app.certs[0].clone(),
            "Издатель не входит в доверенные".into(),
        )],
    });
    capture("report", &app, 1., false, 570.);
    capture("empty", &App::default(), 1., false, 570.);
    assert_eq!(sign.height, 493.);
    assert_eq!(picker.height, 569.);
}
