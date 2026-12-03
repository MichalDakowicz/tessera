//! Embeds the app icon into the executable.

fn main() {
    println!("cargo:rerun-if-changed=assets/app.rc");
    println!("cargo:rerun-if-changed=assets/hidden-t.ico");
    embed_resource::compile("assets/app.rc", embed_resource::NONE).manifest_required().unwrap();
}
