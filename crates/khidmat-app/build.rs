// The .exe embeds the app icon and version info. No manifest: Khidmat runs `asInvoker` (D5); only
// `--elevated <job>` is started with `runas`.
use std::path::PathBuf;

fn main() {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let assets = manifest.join("assets");
    let config = slint_build::CompilerConfiguration::new()
        .with_style("fluent".into())
        .with_include_paths(vec![assets.clone()]);
    slint_build::compile_with_config("ui/app.slint", config).unwrap();

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let icon = assets.join("khidmat.ico");
        println!("cargo:rerun-if-changed={}", icon.display());
        let mut res = winresource::WindowsResource::new();
        if icon.exists() {
            res.set_icon(icon.to_str().unwrap());
        }
        res.set("ProductName", "Khidmat")
            .set("FileDescription", "Khidmat")
            .set("LegalCopyright", "GPL-3.0-or-later");
        // CI (MSVC) has rc.exe; a local GNU toolchain without windres still builds, without the icon.
        if let Err(e) = res.compile() {
            println!("cargo:warning=no icon or version info in the exe: {e}");
        }
    }
}
