fn main() {
    println!("cargo:rerun-if-changed=assets/hashwiz.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        winresource::WindowsResource::new()
            .set_icon("assets/hashwiz.ico")
            .set("CompanyName", "BatchRouter")
            .set("ProductName", "HashWiz")
            .set("FileDescription", "File checksums and duplicate discovery")
            .set("OriginalFilename", "hashwiz.exe")
            .compile_for("hashwiz")
            .expect("compile the HashWiz Windows icon resource");
    }
}
