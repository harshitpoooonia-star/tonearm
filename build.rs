fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        println!("cargo:rerun-if-changed=packaging");
        embed_resource::compile("packaging/windows.rc", embed_resource::NONE).manifest_required().unwrap();
    }
}
