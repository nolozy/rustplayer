use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    println!("cargo:rerun-if-changed=assets/rustplayer.rc");
    println!("cargo:rerun-if-changed=assets/icon_64.rgba");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR not set"));
    let res_obj = out_dir.join("rustplayer_res.o");

    // The version shown in the file's properties always follows Cargo.toml
    let version = env::var("CARGO_PKG_VERSION").expect("CARGO_PKG_VERSION not set");
    let rc = std::fs::read_to_string("assets/rustplayer.rc")
        .expect("assets/rustplayer.rc is missing")
        .replace("@VERSION_COMMAS@", &format!("{},0", version.replace('.', ",")))
        .replace("@VERSION@", &version);
    let rc_path = out_dir.join("rustplayer.rc");
    std::fs::write(&rc_path, rc).expect("could not write rustplayer.rc");

    // Compile Windows .rc icon resource into a COFF object using windres (LLVM-MinGW)
    let windres_candidates = ["x86_64-w64-mingw32-windres", "windres"];
    for tool in windres_candidates {
        let status = Command::new(tool)
            .args([
                "-i",
                rc_path.to_str().unwrap(),
                "-I",
                "assets",
                "-o",
                res_obj.to_str().unwrap(),
                "-O",
                "coff",
            ])
            .status();

        if let Ok(s) = status {
            if s.success() {
                println!("cargo:rustc-link-arg-bins={}", res_obj.display());
                return;
            }
        }
    }
    println!("cargo:warning=windres not found on PATH; exe Explorer icon was not embedded");
}
