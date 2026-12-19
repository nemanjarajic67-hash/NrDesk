fn main() {
    for file in ["app.manifest", "icon.rc", "assets/NrDesk.ico"] {
        println!("cargo:rerun-if-changed={file}");
    }
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("icon.res");
    let kits = std::path::PathBuf::from(std::env::var_os("ProgramFiles(x86)").unwrap())
        .join(r"Windows Kits\10\bin");
    let rc = std::fs::read_dir(kits)
        .unwrap()
        .flatten()
        .map(|e| e.path().join(r"x64\rc.exe"))
        .filter(|p| p.is_file())
        .max()
        .expect("Windows SDK rc.exe");
    assert!(std::process::Command::new(rc)
        .args(["/nologo", "/fo"])
        .arg(&out)
        .arg("icon.rc")
        .status()
        .unwrap()
        .success());
    println!("cargo:rustc-link-arg-bins={}", out.display());
    println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
    println!("cargo:rustc-link-arg-bins=/MANIFESTINPUT:app.manifest");
}
