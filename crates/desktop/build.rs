#![allow(clippy::unwrap_used)]

fn main() {
    println!("cargo:rerun-if-changed=res/lyra.rc");
    println!("cargo:rerun-if-changed=res/logo.ico");

    #[cfg(target_os = "windows")]
    {
        embed_resource::compile(
            "res/lyra.rc",
            embed_resource::ParamsIncludeDirs([std::path::Path::new("res")]),
        )
        .manifest_optional()
        .unwrap();
    }
}
