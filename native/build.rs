fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        // Resource id 1 is also loaded for the tray icon.
        res.set_icon_with_id("assets/icon.ico", "1");
        res.set("ProductName", "SiR Latency Monitor");
        res.set("FileDescription", "SiR Latency Monitor");
        res.set("CompanyName", "SiR_KaMiKaZeE");
        res.set("LegalCopyright", "Copyright (C) 2026 SiR_KaMiKaZeE. GPL-3.0.");
        res.set("OriginalFilename", "sir-latency-monitor.exe");
        if let Err(error) = res.compile() {
            println!("cargo:warning=could not embed the icon: {error}");
        }
    }
}
