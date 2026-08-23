fn main() {
    if cfg!(target_os = "windows") {
        let mut res = winres::WindowsResource::new();
        res.set_icon("src/icons/SsbhEditor.ico");
        res.set("ProductName", "SSBH Editor");
        res.set(
            "FileDescription",
            "View, edit, and validate models for Smash Ultimate",
        );
        res.set("CompanyName", "SMG");
        res.set("LegalCopyright", "SMG");
        res.set("ProductVersion", env!("CARGO_PKG_VERSION"));
        res.set("FileVersion", env!("CARGO_PKG_VERSION"));

        if let Err(e) = res.compile() {
            eprintln!("Warning: Failed to embed Windows resources: {}", e);
        }
    }
}
