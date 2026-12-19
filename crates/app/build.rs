//! Gives the program its icon on Windows.

fn main() {
    println!("cargo:rerun-if-changed=icon");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_resource::compile(
            "icon/rustex.rc",
            embed_resource::ParamsIncludeDirs(["icon"]),
        )
        .manifest_required()
        .expect("the icon can be embedded");
    }
}
