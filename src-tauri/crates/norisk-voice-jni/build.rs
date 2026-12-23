fn main() {
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-cdylib-link-arg=/DELAYLOAD:mfplat.dll");
        println!("cargo:rustc-cdylib-link-arg=delayimp.lib");
    }
}
