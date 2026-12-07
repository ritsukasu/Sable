//! Embeds the application icon and version metadata into the Windows binary.
//! Everything here is a no-op on other platforms.

fn main() {
    println!("cargo:rerun-if-changed=../../packaging/windows/sable.ico");

    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();

    #[cfg(windows)]
    if target_os == "windows" {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("../../packaging/windows/sable.ico");
        res.set("ProductName", "Sable");
        res.set("FileDescription", "Sable image editor");
        res.set("LegalCopyright", "Sable contributors, MIT licensed");
        if let Err(e) = res.compile() {
            // A missing resource compiler should not block a developer build.
            println!("cargo:warning=windows resource not embedded: {e}");
        }
    }

    let _ = target_os;
}
