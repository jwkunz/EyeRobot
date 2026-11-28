//! Compiles the C++ shim and statically links the prebuilt ncnn from
//! `third_party/` (see `fetch.sh`). Linux only: this is a feasibility spike.
use std::{env, path::PathBuf};

fn main() {
    let default = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap())
        .join("../third_party/ncnn/ncnn-20261020-ubuntu-2604");
    let ncnn = env::var("NCNN_DIR").map(PathBuf::from).unwrap_or(default);

    cc::Build::new()
        .cpp(true)
        .file("shim.cpp")
        .include(ncnn.join("include/ncnn"))
        .flag("-fopenmp")
        .std("c++17")
        .compile("ershim");

    println!("cargo:rustc-link-search=native={}", ncnn.join("lib").display());
    // Order matters for static libraries.
    for lib in [
        "ncnn",
        "glslang",
        "SPIRV",
        "MachineIndependent",
        "GenericCodeGen",
        "OSDependent",
        "glslang-default-resource-limits",
    ] {
        println!("cargo:rustc-link-lib=static={lib}");
    }
    for lib in ["stdc++", "gomp", "dl", "pthread"] {
        println!("cargo:rustc-link-lib=dylib={lib}");
    }
    println!("cargo:rerun-if-changed=shim.cpp");
    println!("cargo:rerun-if-env-changed=NCNN_DIR");
}
