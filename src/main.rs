#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod crypto;
mod model;
mod ui;
fn main() {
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
    if let Err(e) = ui::run(path, demo) {
        let message = format!(
            "Не удалось открыть окно FileSign. Убедитесь, что установлен Microsoft Edge WebView2 Runtime.\n\n{e:#}"
        );
        eprintln!("{message}");
        rfd::MessageDialog::new()
            .set_title("FileSign")
            .set_level(rfd::MessageLevel::Error)
            .set_description(message)
            .show();
        std::process::exit(1)
    }
}
