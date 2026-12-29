//! Links the icon and version information into the exe.
fn main() {
    let res = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets").join("top10.res");
    println!("cargo:rerun-if-changed={}", res.display());
    println!("cargo:rustc-link-arg-bins={}", res.display());
}
