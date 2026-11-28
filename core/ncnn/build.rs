//! Compiles the C++ shim and statically links the prebuilt ncnn that
//! `scripts/fetch_deps.py` puts in `third_party/ncnn/<target>/`.
use std::{env, path::PathBuf, process::Command};

const NCNN_LIBS: [&str; 7] = [
    // Order matters for static libraries.
    "ncnn",
    "glslang",
    "SPIRV",
    "MachineIndependent",
    "GenericCodeGen",
    "OSDependent",
    "glslang-default-resource-limits",
];

fn main() {
    let var = |name: &str| env::var(name).unwrap();
    let os = var("CARGO_CFG_TARGET_OS");
    let arch = var("CARGO_CFG_TARGET_ARCH");
    let key = match (os.as_str(), arch.as_str()) {
        ("linux", "x86_64") => "linux-x86_64",
        ("android", "aarch64") => "android-arm64",
        other => panic!("EyeRobot does not support the target {other:?}"),
    };
    let ncnn = env::var_os("EYEROBOT_NCNN_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(var("CARGO_MANIFEST_DIR")).join(format!("../../third_party/ncnn/{key}"))
        });
    let lib_dir = ncnn.join("lib");
    assert!(
        lib_dir.is_dir(),
        "ncnn not found in {}. Run: python3 -I scripts/fetch_deps.py {key}",
        ncnn.display()
    );

    let mut shim = cc::Build::new();
    shim.cpp(true)
        .file("shim.cpp")
        .include(ncnn.join("include/ncnn"))
        .std("c++17");
    shim.flag("-fopenmp");
    if os == "android" {
        shim.cpp_link_stdlib("c++_static");
    }
    shim.compile("eyerobot_shim");

    println!("cargo:rustc-link-search=native={}", lib_dir.display());
    for lib in NCNN_LIBS {
        println!("cargo:rustc-link-lib=static={lib}");
    }

    match os.as_str() {
        "linux" => {
            for lib in ["stdc++", "gomp", "dl", "pthread"] {
                println!("cargo:rustc-link-lib=dylib={lib}");
            }
        }
        "android" => {
            // OpenMP ships inside the NDK compiler, not the sysroot.
            let compiler = shim.get_compiler();
            let output = Command::new(compiler.path())
                .args(compiler.args())
                .arg("-print-resource-dir")
                .output()
                .expect("ask the NDK compiler for its resource directory");
            let resources = PathBuf::from(String::from_utf8_lossy(&output.stdout).trim());
            println!(
                "cargo:rustc-link-search=native={}",
                resources.join("lib/linux/aarch64").display()
            );
            println!("cargo:rustc-link-lib=static=omp");
            // c++abi sits in the NDK sysroot, which only the linker searches,
            // so no kind is given. It exists there as a static library only.
            for lib in ["c++abi", "android", "jnigraphics", "log", "dl"] {
                println!("cargo:rustc-link-lib={lib}");
            }
        }
        _ => unreachable!("other targets were rejected above"),
    }

    println!("cargo:rerun-if-changed=shim.cpp");
    println!("cargo:rerun-if-changed={}", lib_dir.display());
    println!("cargo:rerun-if-env-changed=EYEROBOT_NCNN_DIR");
}
