use std::{env, path::PathBuf};

include!("../../build-support/resolve.rs");

fn main() {
    println!("cargo:rerun-if-changed=docs");
    println!("cargo:rerun-if-changed=../core/docs/rules");
    println!("cargo:rerun-if-changed=../../build-support/resolve.rs");
    let root = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let rules = load_rules(&root.join("../core/docs/rules"));
    let instructions =
        fs::read_to_string(root.join("docs/instructions.md")).expect("read instructions");
    let consts = [("INSTRUCTIONS", resolve(&instructions, &rules))];
    let out = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR")).join("server_docs.rs");
    generate(&rules, &root.join("docs/tools"), &consts, &out);
}
