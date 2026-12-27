fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var_os("CARGO_CFG_WINDOWS").is_none() {
        return;
    }
    // GPUI may already link an en-US manifest. Use a neutral resource so
    // TaskDialogIndirect also resolves on Windows with other UI languages.
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rerun-if-changed=kadroskop.rc");
        println!("cargo:rerun-if-changed=kadroskop.manifest");
        embed_resource::compile("kadroskop.rc", embed_resource::NONE)
            .manifest_required()
            .expect("failed to compile the Kadroskop Windows manifest");
    } else {
        println!("cargo:rerun-if-changed=kadroskop.manifest");
        embed_manifest::embed_manifest_file("kadroskop.manifest")
            .expect("failed to embed the Kadroskop Windows manifest");
    }
}
