fn main() {
    println!("cargo::rustc-check-cfg=cfg(milu_disable_update_check)");
    println!("cargo::rerun-if-env-changed=MILU_DEER_DISABLE_UPDATE_CHECK");
    println!("cargo::rerun-if-env-changed=MILU_DEER_ENABLE_UPDATE_CHECK");

    let disabled_flag = std::env::var("MILU_DEER_DISABLE_UPDATE_CHECK")
        .ok()
        .map(|v| v.trim().to_ascii_lowercase());
    let enabled_flag = std::env::var("MILU_DEER_ENABLE_UPDATE_CHECK")
        .ok()
        .map(|v| v.trim().to_ascii_lowercase());

    let disabled_by_env = matches!(
        disabled_flag.as_deref(),
        Some("1" | "true" | "yes" | "on")
    ) || matches!(
        enabled_flag.as_deref(),
        Some("0" | "false" | "no" | "off")
    );

    if disabled_by_env {
        println!("cargo::rustc-cfg=milu_disable_update_check");
    }
}
