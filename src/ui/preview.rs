//! Optional WebView2 smoke test. Uses only the fictional --demo model and
//! captures the embedded view itself, never the Windows desktop.
use super::*;
use base64::Engine;
use std::sync::mpsc;
use tao::platform::{run_return::EventLoopExtRunReturn, windows::EventLoopBuilderExtWindows};
use webview2_com::{CallDevToolsProtocolMethodCompletedHandler, wait_with_pump};

fn inspect(view: &WebView, script: &str) -> String {
    let (tx, rx) = mpsc::channel();
    view.evaluate_script_with_callback(script, move |v| {
        let _ = tx.send(v);
    })
    .unwrap();
    wait_with_pump(rx).unwrap()
}

fn capture(view: &WebView, name: &str) {
    let (tx, rx) = mpsc::channel();
    let done =
        CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |status, result| {
            let _ = tx.send(status.map(|_| result));
            Ok(())
        }));
    unsafe {
        view.webview()
            .CallDevToolsProtocolMethod(
                &HSTRING::from("Page.captureScreenshot"),
                &HSTRING::from(r#"{"format":"png","captureBeyondViewport":false}"#),
                &done,
            )
            .unwrap();
    }
    let raw = wait_with_pump(rx).unwrap().unwrap();
    let data: serde_json::Value = serde_json::from_str(&raw).unwrap();
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data["data"].as_str().unwrap())
        .unwrap();
    std::fs::create_dir_all("work/ui").unwrap();
    std::fs::write(format!("work/ui/{name}.png"), bytes).unwrap();
}

#[test]
#[ignore = "Requires desktop Windows with WebView2"]
fn preview_dialog() {
    let mut events = EventLoopBuilder::<Event>::with_user_event()
        .with_any_thread(true)
        .build();
    let proxy = events.create_proxy();
    let window = builder().build(&events).unwrap();
    let view = build_view(&window, proxy.clone()).unwrap();
    let mut app = App::example();
    let mut step = 0;
    let start = Instant::now();
    let mut check = start + Duration::from_secs(8);
    events.run_return(|event, _, flow| {
        *flow = ControlFlow::WaitUntil(check);
        if start.elapsed() > Duration::from_secs(14) {
            *flow = ControlFlow::Exit;
            return;
        }
        if let Native::UserEvent(Event::Message(Message { command, .. })) = event {
            match command {
                Command::Resize { height } => {
                    resize(&window, height);
                    check = Instant::now() + Duration::from_millis(250);
                }
                Command::Filter {query} => {
                    send(&view, app.filter(&query)).unwrap();
                    check = Instant::now() + Duration::from_millis(250);
                }
                cmd => {
                    app.command(cmd, &window, &proxy);
                    app.revision += 1;
                    send(&view, app.state()).unwrap();
                }
            }
            *flow = ControlFlow::WaitUntil(check);
        } else if Instant::now() >= check {
            let layout = inspect(&view, "[location.href,innerWidth,innerHeight,document.querySelector('h1')?.textContent]");
            println!("step {step}: {layout}");
            check = Instant::now() + Duration::from_secs(3);
            *flow = ControlFlow::WaitUntil(check);
            assert_eq!(inspect(&view, "document.querySelector('main').scrollWidth <= document.querySelector('main').clientWidth && document.querySelector('footer').getBoundingClientRect().bottom <= innerHeight + 1"), "true");
            let present = |app: &mut App| {
                app.revision += 1;
                send(&view,app.state()).unwrap();
            };
            match step {
                0 => {
                    assert!(layout.contains("Подписать доверенность"));
                    capture(&view, "sign");
                    view.evaluate_script("document.querySelector('.khead button').click()").unwrap();
                }
                1 => {
                    assert!(layout.contains("Выбрать сертификат"));
                    capture(&view, "picker");
                    view.evaluate_script("const q=document.querySelector('input'); q.value='B207'; q.dispatchEvent(new Event('input'))").unwrap();
                }
                2 => {
                    assert_eq!(inspect(&view, "document.querySelectorAll('.item:not([hidden])').length===1 && document.querySelector('.primary').disabled"), "true");
                    view.evaluate_script("document.querySelector('.item:not([hidden])').click(); document.querySelector('.primary').click()").unwrap();
                }
                3 => {
                    assert_eq!(app.selected, Some(1));
                    assert_eq!(inspect(&view,"document.querySelector('.valid').textContent.endsWith('01.03.2027')"),"true");
                    view.evaluate_script("document.querySelector('.khead button').click()").unwrap();
                }
                4 => {
                    view.evaluate_script("document.querySelector('.item input').click(); document.dispatchEvent(new KeyboardEvent('keydown',{key:'Escape'}))").unwrap();
                }
                5 => {
                    assert_eq!(app.selected, Some(1));
                    app = App {revision: app.revision, ..App::example()};
                    app.demo = false;
                    app.certs[0].from = 0;
                    app.certs[0].until = 4102444800;
                    let name = format!(r"C:\Доверенности\ООО Маяк\ON_EMCHD_{}_20261224_52799477-833a-4186-a52b-76c091a3407c.xml", "0123456789".repeat(10));
                    app.path = Some(name.into());
                    app.output = app.path.as_ref().map(|p| p.with_extension("sig"));
                    app.mchd.as_mut().unwrap().issuer = "ООО «Маяк» <текст> & партнёры".into();
                    present(&mut app);
                }
                6 => {
                    assert_eq!(inspect(&view, "document.querySelector('dd').textContent.includes('<текст>') && document.querySelector('.path .tail').textContent.endsWith('.sig')"), "true");
                    capture(&view, "long");
                    app.screen = Screen::Confirm {replace:true};
                    present(&mut app);
                }
                7 => {
                    capture(&view, "confirm");
                    app.screen = Screen::Form;
                    app.original = app.path.take();
                    app.path = app.output.take();
                    app.mchd = None;
                    app.selected = None;
                    present(&mut app);
                }
                8 => {
                    assert!(layout.contains("Проверить подпись"));
                    capture(&view, "verify");
                    app.screen = Screen::Result;
                    app.report = Some(crate::crypto::Verification {
                        message: "Подпись соответствует файлу".into(),
                        valid: true,
                        signers: vec![(app.certs[0].clone(), "Издатель не входит в доверенные".into())],
                    });
                    present(&mut app);
                }
                9 => {
                    assert!(layout.contains("Подпись соответствует файлу"));
                    capture(&view, "report");
                    app = App { revision:app.revision, ..Default::default() };
                    present(&mut app);
                }
                10 => {
                    assert!(layout.contains("Выберите файл"));
                    capture(&view, "empty");
                    *flow = ControlFlow::Exit;
                }
                _ => { *flow = ControlFlow::Exit; return; }
            }
            step += 1;
        }
    });
    assert_eq!(step, 11);
}
