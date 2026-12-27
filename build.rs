fn main() {
    println!("cargo:rerun-if-changed=assets/m55.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        winresource::WindowsResource::new()
            .set_icon("assets/m55.ico")
            .set("FileDescription", "M55 Control")
            .set("ProductName", "M55 Control")
            .compile()
            .expect("Could not embed the Windows application icon");
    }
}
