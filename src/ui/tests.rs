use super::*;
use serde_json::json;

#[test]
fn picker_commits_only_a_visible_available_choice() {
    let mut app = App::example();
    app.screen = Screen::Picker;
    assert_eq!(app.filter("маяк иванов")["matches"], json!([0, 1]));
    assert_eq!(app.filter("нет такого")["matches"], json!([]));
    app.apply(0, "B207");
    app.apply(2, "");
    app.apply(100, "");
    assert_eq!(app.selected, Some(0));
    assert!(app.auto && app.screen == Screen::Picker);
    app.apply(1, "B207");
    assert_eq!(app.selected, Some(1));
    assert!(!app.auto && app.screen == Screen::Form);
    assert_eq!(app.state()["certificate"]["until"], "01.03.2027");
}

#[test]
fn rendering_limits_certificate_data_to_the_current_screen() {
    let mut app = App::example();
    app.certs[0].thumb = "private-thumb".into();
    let form = app.state();
    assert!(form.get("certs").is_none());
    assert_eq!(form["screen"], "sign");
    assert!(form["explanation"].as_str().unwrap().contains("ОГРН"));
    app.screen = Screen::Picker;
    let picker = app.state();
    assert_eq!(picker["certs"].as_array().unwrap().len(), 3);
    let json = picker.to_string();
    assert!(!json.contains("private-thumb"));
    assert!(!json.contains(&app.certs[0].snils));
}

#[test]
fn verify_requires_original_and_busy_prevents_another_operation() {
    let mut app = App {
        path: Some("document.SIG".into()),
        ..Default::default()
    };
    assert_eq!(app.state()["screen"], "verify");
    assert!(!app.ready());
    app.original = Some("document.xml".into());
    assert!(app.ready());
    app.busy = Some("Проверяем подпись…");
    assert!(!app.ready());
}

#[test]
fn unknown_requests_and_arbitrary_resources_are_rejected() {
    assert!(
        serde_json::from_str::<Message>(r#"{"action":"openPath","path":"other.xml"}"#).is_err()
    );
    assert!(
        serde_json::from_str::<Message>(r#"{"action":"apply","index":-1,"query":""}"#).is_err()
    );
    assert!(
        serde_json::from_str::<Message>(r#"{"action":"apply","index":1,"query":"","extra":true}"#)
            .is_err()
    );
    assert_eq!(window::resource("/../README.md").status(), 404);
    assert_eq!(window::resource("/style.css").status(), 200);
}
