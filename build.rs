//! Gives the Windows program its icon and version details.

fn main() {
    println!("cargo:rerun-if-changed=assets/lightplay.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut resource = winresource::WindowsResource::new();
    resource.set_icon("assets/lightplay.ico").set("ProductName", "LightPlay").set("FileDescription", "LightPlay");
    if let Err(e) = resource.compile() {
        println!("cargo:warning=no icon in the program: {e}");
    }
}
