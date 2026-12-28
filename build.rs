//! Puts the icon and version into the exe. Needs the resource compiler of
//! Windows, so a build from another system goes without.
fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    if cfg!(windows) {
        winresource::WindowsResource::new()
            .set_icon("assets/icon.ico")
            .set("ProductName", "DiskGrove")
            .set("FileDescription", "DiskGrove")
            .compile()
            .expect("resource compiler");
    }
}
