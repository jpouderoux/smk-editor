//! Windows: icon and description of the program, shown by the Explorer and the taskbar.
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/icon/smk-editor.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        winresource::WindowsResource::new()
            .set_icon("assets/icon/smk-editor.ico")
            .set("ProductName", "SMK Editor")
            .set("FileDescription", "SMK Editor")
            .compile()
            .expect("the resource compiler (windres) is needed");
    }
}
