fn main() {
    println!("cargo:rerun-if-changed=assets/mchost.ico");
    #[cfg(target_os = "windows")]
    {
        if std::path::Path::new("assets/mchost.ico").exists() {
            let mut res = winres::WindowsResource::new();
            res.set_icon("assets/mchost.ico");
            res.set("ProductName", "mchost");
            res.set(
                "FileDescription",
                "mchost — host server Minecraft Fabric 26.1.2 (panel web lokal)",
            );
            res.set("FileVersion", env!("CARGO_PKG_VERSION"));
            res.set("ProductVersion", env!("CARGO_PKG_VERSION"));
            res.set("LegalCopyright", "MIT");
            if let Err(e) = res.compile() {
                println!("cargo:warning=winres gagal menanam icon: {e}");
            }
        }
    }
}
