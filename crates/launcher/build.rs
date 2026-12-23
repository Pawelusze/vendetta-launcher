fn main() {
    println!("cargo:rerun-if-changed=../../packaging/icons/icon.ico");
    #[cfg(windows)]
    if let Err(error) = winresource::WindowsResource::new()
        .set_icon("../../packaging/icons/icon.ico")
        .set("ProductName", "Vendetta")
        .set("FileDescription", "Vendetta")
        .compile()
    {
        panic!("failed to embed the Windows icon: {error}");
    }
}
