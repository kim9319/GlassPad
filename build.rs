fn main() {
    #[cfg(target_os = "windows")]
    {
        println!("cargo:rerun-if-changed=assets/glasspad.ico");
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/glasspad.ico");
        res.set("ProductName", "GlassPad");
        res.set("FileDescription", "GlassPad - Lightweight Translucent Notepad");
        res.set("OriginalFilename", "rust-notepad.exe");
        res.compile().expect("Failed to embed Windows icon resource");
    }
}
