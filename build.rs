// Embeds the Windows icon and version info into ferrocut.exe; other targets are untouched

fn main() {
    println!("cargo:rerun-if-changed=assets/windows/ferrocut.rc");
    println!("cargo:rerun-if-changed=assets/windows/ferrocut.ico");
    println!("cargo:rerun-if-env-changed=FERROCUT_RES");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    // A precompiled .res file can be supplied for cross builds without a resource compiler
    if let Ok(res) = std::env::var("FERROCUT_RES") {
        println!("cargo:rustc-link-arg-bins={res}");
        return;
    }
    if let Err(e) = embed_resource::compile("assets/windows/ferrocut.rc", embed_resource::NONE).manifest_optional() {
        println!("cargo:warning=Windows resources were not embedded: {e}");
    }
}
