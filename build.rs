fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/filesign.ico");
        res.set("FileDescription", "FileSign — Электронная подпись");
        res.set("ProductName", "FileSign");
        res.set("LegalCopyright", "FileSign contributors");
        res.compile().expect("Windows resource compilation");
    }
}
