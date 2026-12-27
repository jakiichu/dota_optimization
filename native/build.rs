fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var_os("CARGO_CFG_WINDOWS").is_some() {
        // GPUI imports TaskDialogIndirect, which requires Common Controls v6.
        embed_manifest::embed_manifest(embed_manifest::new_manifest("Kadroskop"))
            .expect("failed to embed the Kadroskop Windows manifest");
    }
}
