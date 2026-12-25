fn main() {
    println!("cargo:rerun-if-changed=assets/hashwiz.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        for binary in ["hwz", "hashwiz", "hashwiz-desktop"] {
            winresource::WindowsResource::new()
                .set_icon("assets/hashwiz.ico")
                .set("CompanyName", "BatchRouter")
                .set("ProductName", "HashWiz")
                .set("FileDescription", "File checksums and duplicate discovery")
                .set("OriginalFilename", &format!("{binary}.exe"))
                .compile_for(binary)
                .expect("compile the HashWiz Windows icon resource");
        }
    }
}
