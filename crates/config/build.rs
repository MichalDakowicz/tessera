//! Embeds the app icon, shared with the shell, into the executable.

fn main() {
    println!("cargo:rerun-if-changed=../shell/assets/app.rc");
    println!("cargo:rerun-if-changed=../shell/assets/hidden-t.ico");
    embed_resource::compile("../shell/assets/app.rc", embed_resource::NONE).manifest_required().unwrap();
}
