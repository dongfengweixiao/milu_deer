fn main() {
    println!("cargo::rustc-check-cfg=cfg(milu_has_fuse3)");
    println!("cargo::rerun-if-changed=src/vfs/fuse3_bridge.c");
    println!("cargo::rerun-if-env-changed=MILU_DEER_DISABLE_FUSE3");

    #[cfg(target_os = "linux")]
    {
        let fuse3_disabled = matches!(
            std::env::var("MILU_DEER_DISABLE_FUSE3").as_deref(),
            Ok("1" | "true" | "TRUE" | "yes" | "YES")
        );
        if !fuse3_disabled && std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("linux") {
            match pkg_config::Config::new()
                .atleast_version("3.0")
                .probe("fuse3")
            {
                Ok(lib) => {
                    let mut build = cc::Build::new();
                    build
                        .file("src/vfs/fuse3_bridge.c")
                        .define("FUSE_USE_VERSION", "31")
                        .flag_if_supported("-Wall")
                        .flag_if_supported("-Wextra");
                    for inc in &lib.include_paths {
                        build.include(inc);
                    }
                    build.compile("milu_fuse3_bridge");
                    println!("cargo::rustc-cfg=milu_has_fuse3");
                }
                Err(err) => {
                    println!(
                        "cargo::warning=libfuse3 (pkg-config fuse3 >= 3.0) not found ({err}); Linux FUSE3 on-demand mounting disabled"
                    );
                }
            }
        }
    }
}
