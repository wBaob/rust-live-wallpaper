fn main() {
    println!("cargo:rerun-if-changed=web-experiment.manifest");
    if std::env::var_os("CARGO_CFG_WINDOWS").is_some()
        && std::env::var_os("CARGO_FEATURE_WEB_EXPERIMENT").is_some()
    {
        embed_manifest::embed_manifest_file("web-experiment.manifest")
            .expect("could not embed web experiment manifest");
    }
}
