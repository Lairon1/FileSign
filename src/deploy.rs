#![windows_subsystem = "windows"]
use windows::{Foundation::Uri, Management::Deployment::*, core::HSTRING};
const NAME: &str = "FileSign.Internal";
const PUBLISHER: &str = "CN=FileSign Internal, OID.2.25.311729368913984317654407730594956997722=1";
fn check(result: DeploymentResult) -> anyhow::Result<()> {
    let code = result.ExtendedErrorCode()?;
    if code.is_err() {
        anyhow::bail!("{} {}", code, result.ErrorText()?)
    }
    Ok(())
}
fn run() -> anyhow::Result<()> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let manager = PackageManager::new()?;
    if args.first().is_some_and(|s| s == "remove") {
        for pkg in manager.FindPackagesByNamePublisher(&NAME.into(), &PUBLISHER.into())? {
            let id = pkg.Id()?;
            check(
                manager
                    .DeprovisionPackageForAllUsersAsync(&id.FamilyName()?)?
                    .get()?,
            )?;
            check(
                manager
                    .RemovePackageWithOptionsAsync(
                        &id.FullName()?,
                        RemovalOptions::RemoveForAllUsers,
                    )?
                    .get()?,
            )?;
        }
    } else {
        let package = std::env::current_exe()?
            .parent()
            .unwrap()
            .join("FileSign.msix");
        let path = std::fs::canonicalize(package)?
            .to_string_lossy()
            .trim_start_matches(r"\\?\")
            .replace('\\', "/");
        let uri = Uri::CreateUri(&HSTRING::from(format!("file:///{path}")))?;
        let stage = StagePackageOptions::new()?;
        stage.SetAllowUnsigned(true)?;
        check(manager.StagePackageByUriAsync(&uri, &stage)?.get()?)?;
        let add = AddPackageOptions::new()?;
        add.SetAllowUnsigned(true)?;
        check(manager.AddPackageByUriAsync(&uri, &add)?.get()?)?;
        let mut found = false;
        for pkg in manager.FindPackagesByNamePublisher(&NAME.into(), &PUBLISHER.into())? {
            found = true;
            check(
                manager
                    .ProvisionPackageForAllUsersAsync(&pkg.Id()?.FamilyName()?)?
                    .get()?,
            )?;
        }
        if !found {
            anyhow::bail!("Пакет FileSign не найден после регистрации")
        }
    }
    Ok(())
}
fn main() {
    let result = run();
    if let Some(dir) = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.to_owned()))
    {
        let text = match &result {
            Ok(()) => "Регистрация завершена.".into(),
            Err(e) => format!("Ошибка регистрации расширения Windows 11\n{e:#}"),
        };
        let _ = std::fs::write(dir.join("deploy-status.txt"), text);
    }
    std::process::exit(if result.is_ok() { 0 } else { 1 });
}
