fn main() {
    println!("cargo:rerun-if-changed=assets/aeziol.ico");
    println!("cargo:rerun-if-changed=assets/aeziol.rc");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_resource::compile_for("assets/aeziol.rc", ["aeziol"], embed_resource::NONE)
            .manifest_required()
            .expect("compile the original Aeziol icon");
    }
}
