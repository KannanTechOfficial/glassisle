//! Gives the program its icon, its manifest and what Explorer says about it.
fn main() {
    // Utility: on Linux there is nothing of that.
    if std::env::var_os("CARGO_CFG_WINDOWS").is_none() {
        return;
    }
    static_vcruntime::metabuild();
    // Utility: a Windows Server without the Wireless LAN Service has no wlanapi.dll, and the program has to start there too.
    if std::env::var("CARGO_CFG_TARGET_ENV").is_ok_and(|e| e == "msvc") {
        println!("cargo:rustc-link-arg-bins=/DELAYLOAD:wlanapi.dll");
        println!("cargo:rustc-link-arg-bins=delayimp.lib");
    }
    println!("cargo:rerun-if-changed=res");
    println!("cargo:rerun-if-env-changed=UTILITY_EDITION");
    let name = if std::env::var("UTILITY_EDITION").is_ok_and(|e| e == "store") { "Desktop Utility & Widgets" } else { "GlassIsle" };
    let mut r = winresource::WindowsResource::new();
    r.set_icon("res/smooth.ico")
        .set_manifest_file("res/smooth.manifest")
        .set("ProductName", name)
        .set("FileDescription", "Utility Widgets")
        .set("CompanyName", "Tahsan Ahmed Rafat")
        .set("Comments", "A changed copy of Smooth by fursonek, https://github.com/fursonek/smooth")
        .set("OriginalFilename", "utility-widgets.exe")
        .set("InternalName", "utility-widgets")
        .set("LegalCopyright", &format!("Smooth contributors, GPL-3.0; changed for {name}"));
    if let Err(e) = r.compile() {
        // The program works without it, for those who build without the resource compiler.
        println!("cargo:warning=no icon: {e}");
    }
}
