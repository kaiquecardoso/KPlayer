fn main() {
    println!("cargo:rerun-if-changed=../../assets/kplayer.ico");
    println!("cargo:rerun-if-changed=kplayer.manifest");
    let mut r = winresource::WindowsResource::new();
    r.set_icon("../../assets/kplayer.ico").set_manifest_file("kplayer.manifest");
    r.set("ProductName", "KPlayer").set("FileDescription", "KPlayer").set_language(0x0416);
    r.compile().expect("recursos do Windows");
}
