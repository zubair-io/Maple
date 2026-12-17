//! Gives the Windows executable the Maple icon and its version details (#6641). GPUI
//! takes the window's icon from icon resource 1, which is the id `set_icon` writes.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let icon = "../windows/Maple.WinUI/Assets/maple.ico";
    println!("cargo:rerun-if-changed={icon}");
    let for_windows = std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "windows");
    // The resource compiler ships with the Windows toolchain, so a cross build has none.
    if !for_windows || !cfg!(windows) {
        return;
    }
    let mut resource = winresource::WindowsResource::new();
    resource
        .set_icon(icon)
        .set("ProductName", "Maple")
        .set("FileDescription", "Maple")
        .set("CompanyName", "Just Maple");
    if let Err(error) = resource.compile() {
        panic!("could not compile the Windows resources: {error}");
    }
}
