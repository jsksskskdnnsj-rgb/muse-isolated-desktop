use std::path::{Path, PathBuf};
use std::process::Command;

fn find_windres() -> Option<PathBuf> {
    for cand in [
        "windres",
        r"C:\msys64\ucrt64\bin\windres.exe",
        "x86_64-w64-mingw32-windres",
        "llvm-windres",
    ] {
        let p = Path::new(cand);
        if p.is_absolute() {
            if p.exists() {
                return Some(p.to_path_buf());
            }
        } else if Command::new(cand).arg("--version").output().is_ok() {
            return Some(p.to_path_buf());
        }
    }
    None
}

fn main() {
    for lib in [
        "user32",
        "gdi32",
        "ole32",
        "oleaut32",
        "advapi32",
        "shell32",
        "comctl32",
        "kernel32",
        "msimg32",
    ] {
        println!("cargo:rustc-link-lib={}", lib);
    }

    println!("cargo:rerun-if-changed=app.rc");
    println!("cargo:rerun-if-changed=app.manifest");

    let out_dir = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR not set"));
    let res_obj = out_dir.join("app_res.o");
    let windres = find_windres().expect("windres not found (needed to embed Win10/11 RT_MANIFEST)");
    let status = Command::new(&windres)
        .args(["-i", "app.rc", "-O", "coff", "-o"])
        .arg(&res_obj)
        .status()
        .expect("failed to invoke windres");
    if !status.success() {
        panic!("windres failed with status: {status}");
    }
    println!("cargo:rustc-link-arg={}", res_obj.display());
}
