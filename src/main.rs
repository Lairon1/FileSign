#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod crypto;
mod model;
mod ui;
fn main() -> eframe::Result<()> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.first().is_some_and(|x| x == "--verify-cli") {
        let result = (|| -> anyhow::Result<()> {
            let d = crypto::read_file(std::path::Path::new(
                args.get(1).ok_or_else(|| anyhow::anyhow!("source"))?,
            ))?;
            let s = crypto::read_file(std::path::Path::new(
                args.get(2).ok_or_else(|| anyhow::anyhow!("signature"))?,
            ))?;
            let dest = args.get(3).ok_or_else(|| anyhow::anyhow!("report"))?;
            let r = match crypto::verify(&d, &s) {
                Ok(r) => r,
                Err(e) => {
                    std::fs::write(dest, format!("error=true\n{e:#}"))?;
                    return Err(e);
                }
            };
            std::fs::write(
                dest,
                format!(
                    "valid={}\nsigners={}\n{}",
                    r.valid,
                    r.signers.len(),
                    r.signers
                        .iter()
                        .map(|(_, t)| t.as_str())
                        .collect::<Vec<_>>()
                        .join("\n")
                ),
            )?;
            if !r.valid {
                anyhow::bail!("invalid")
            }
            Ok(())
        })();
        std::process::exit(if result.is_ok() { 0 } else { 2 })
    }
    let demo = args.iter().any(|a| a == "--demo");
    let path = args
        .iter()
        .find(|x| !x.to_string_lossy().starts_with("--"))
        .map(std::path::PathBuf::from);
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([780.0, 720.0])
            .with_min_inner_size([640.0, 550.0])
            .with_icon(
                eframe::icon_data::from_png_bytes(include_bytes!("../assets/logo.png"))
                    .expect("icon"),
            ),
        ..Default::default()
    };
    eframe::run_native(
        "FileSign • Электронная подпись",
        options,
        Box::new(move |cc| Ok(Box::new(ui::App::new(cc, path, demo)))),
    )
}
