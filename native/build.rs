fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        // Resource id 1 is also loaded for the tray icon.
        res.set_icon_with_id("assets/icon.ico", "1");
        res.set("ProductName", "NetPulse");
        res.set("FileDescription", "NetPulse");
        res.set("CompanyName", "NetPulse");
        res.set("LegalCopyright", "NetPulse");
        res.set("OriginalFilename", "NetPulse.exe");
        if let Err(error) = res.compile() {
            println!("cargo:warning=could not embed the icon: {error}");
        }
    }
}
