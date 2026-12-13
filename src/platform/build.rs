// The language registry (spec 210): `languages.toml` is read here, with the
// same parser the crate answers with, so a malformed entry, a tag written
// twice or a parent the file does not name stops the build rather than a
// reader. `LANGUAGES` is written from it.
#[allow(dead_code)]
#[path = "src/i18n/registry.rs"]
mod registry;

// `just check-linux` sets this so the glibc-only block in `db.rs` is
// typechecked on a Mac. The cfg has to come from the build script: extra
// arguments after `cargo rustc --` are not part of the fingerprint, so they
// replace the host library and the next test links `malloc_trim`.
fn main() {
    println!("cargo:rerun-if-env-changed=XLARGE_CHECK_LINUX_GNU");
    if std::env::var_os("XLARGE_CHECK_LINUX_GNU").is_some() {
        println!("cargo:rustc-cfg=xlarge_check_linux_gnu");
    }
    languages();
}

fn languages() {
    println!("cargo:rerun-if-changed=languages.toml");
    println!("cargo:rerun-if-changed=src/i18n/registry.rs");
    let root = std::path::PathBuf::from(
        std::env::var_os("CARGO_MANIFEST_DIR").expect("cargo names the package's folder"),
    );
    let source = std::fs::read_to_string(root.join("languages.toml"))
        .expect("src/platform/languages.toml is readable");
    let registry = registry::Registry::parse(&source).unwrap_or_else(|err| panic!("{err}"));
    let shipped: Vec<String> = registry
        .shipped()
        .map(|locale| format!("{:?}", locale.tag))
        .collect();
    let code = format!(
        "/// The languages the shell ships: the `shipped` entries of\n\
         /// `languages.toml`, in its order (spec 210). A module may ship more.\n\
         pub const LANGUAGES: [&str; {}] = [{}];\n",
        shipped.len(),
        shipped.join(", ")
    );
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").expect("cargo names OUT_DIR"));
    std::fs::write(out.join("languages.rs"), code).expect("OUT_DIR is writable");
}
