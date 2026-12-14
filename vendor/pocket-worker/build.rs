fn main() {
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap());
    std::fs::write(
        out.join("embedded.rs"),
        "pub const CONFIGS: &[(&str, &str)] = &[];\n",
    )
    .unwrap();
}
