fn main() {
    // Exported runtime snapshots do not include the RPG sources or this build script.
    println!("cargo::rustc-cfg=nova_runtime_rpg");
}
