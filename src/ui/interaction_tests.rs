use super::*;
use tao::platform::windows::EventLoopBuilderExtWindows;

#[test]
#[ignore = "Requires desktop Windows"]
fn native_interaction() {
    let events = EventLoopBuilder::<Event>::with_user_event()
        .with_any_thread(true)
        .build();
    let proxy = events.create_proxy();
    let window = WindowBuilder::new()
        .with_visible(false)
        .build(&events)
        .unwrap();
    let fonts = Fonts::new(1.).unwrap();
    let mut d = Dialog {
        app: App::example(),
        ..Default::default()
    };
    let update = |d: &mut Dialog| {
        d.page = layout::build(&d.app, &mut d.ui, &fonts, 555., 570., false);
    };
    let click = |d: &mut Dialog, cmd| {
        let r = d.page.bounds(cmd).unwrap();
        d.pointer = (r.x + r.w / 2., r.y + r.h / 2.);
        d.mouse(ElementState::Pressed, &window, &fonts, &proxy);
        d.mouse(ElementState::Released, &window, &fonts, &proxy);
    };
    update(&mut d);
    click(&mut d, Command::Pick);
    update(&mut d);
    assert!(d.app.screen == Screen::Picker);
    assert_eq!(d.ui.focus, Some(Command::Search));
    d.key(KeyCode::KeyB, Some("B"), false, &window, &proxy);
    d.key(KeyCode::Digit2, Some("2"), false, &window, &proxy);
    d.key(KeyCode::Digit0, Some("0"), false, &window, &proxy);
    d.key(KeyCode::Digit7, Some("7"), false, &window, &proxy);
    update(&mut d);
    assert_eq!(d.ui.editor.text, "B207");
    assert!(!d.ui.can_apply(&d.app));
    assert!(d.page.bounds(Command::Radio(0)).is_none());
    assert!(d.page.bounds(Command::Apply).is_none());
    d.key(KeyCode::ArrowDown, None, false, &window, &proxy);
    update(&mut d);
    assert_eq!(d.ui.draft, Some(1));
    click(&mut d, Command::Apply);
    update(&mut d);
    assert_eq!(d.app.selected, Some(1));
    assert!(d.app.screen == Screen::Form);
    assert_eq!(d.ui.focus, Some(Command::Pick));
    click(&mut d, Command::Pick);
    update(&mut d);
    click(&mut d, Command::Radio(0));
    d.key(KeyCode::Escape, None, false, &window, &proxy);
    update(&mut d);
    assert_eq!(d.app.selected, Some(1));
    click(&mut d, Command::Proceed);
    update(&mut d);
    assert!(d.app.screen == Screen::Result);
    click(&mut d, Command::Back);
    update(&mut d);
    assert!(d.app.screen == Screen::Form);
    d.app.busy = Some("Подписываем файл…");
    d.invoke(Command::Close, &window, &proxy);
    assert!(!d.done);
}
