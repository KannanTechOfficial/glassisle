/// The manifest says which Windows it is made for and that it starts without
/// administrator rights. The one Tauri brings has only the newer controls.
fn main() {
    println!("cargo:rerun-if-changed=app.manifest");
    // A Windows Server without the Wireless LAN Service has no wlanapi.dll, and the program has to start there too.
    if std::env::var("CARGO_CFG_TARGET_ENV").is_ok_and(|e| e == "msvc") {
        println!("cargo:rustc-link-arg-bins=/DELAYLOAD:wlanapi.dll");
        println!("cargo:rustc-link-arg-bins=delayimp.lib");
    }
    let windows = tauri_build::WindowsAttributes::new().app_manifest(include_str!("app.manifest"));
    let attributes = tauri_build::Attributes::new().windows_attributes(windows);
    if let Err(error) = tauri_build::try_build(attributes) {
        println!("cargo:warning={error:#}");
        std::process::exit(1);
    }
}
