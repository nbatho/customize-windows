use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    for path in [
        "resources/app.rc",
        "resources/app.manifest",
        "resources/app.ico",
    ] {
        println!("cargo:rerun-if-changed={path}");
    }
    if env::var("TARGET").as_deref() != Ok("x86_64-pc-windows-msvc") {
        return;
    }

    // XAML Diagnostics resolves the two COM entry points at runtime. Keep
    // them exported by the DLL but out of an unused import library (LNK4104).
    println!("cargo:rustc-link-arg-cdylib=/NOIMPLIB");

    println!("cargo:rerun-if-env-changed=RC");
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("missing OUT_DIR"));
    let version = env!("CARGO_PKG_VERSION");
    let major = env!("CARGO_PKG_VERSION_MAJOR");
    let minor = env!("CARGO_PKG_VERSION_MINOR");
    let patch = env!("CARGO_PKG_VERSION_PATCH");
    fs::write(
        out.join("version.h"),
        format!("#define APP_VERSION {major},{minor},{patch},0\n#define APP_VERSION_TEXT \"{version}\"\n"),
    )
    .expect("could not write version.h");

    let resource = out.join("app.res");
    let compiler = env::var_os("RC").unwrap_or_else(|| "rc.exe".into());
    let status = Command::new(compiler)
        .args(["/nologo", "/I"])
        .arg(&out)
        .arg("/fo")
        .arg(&resource)
        .arg("resources/app.rc")
        .status()
        .expect("could not start rc.exe; use Developer PowerShell with the Windows SDK or set RC");
    assert!(status.success(), "rc.exe failed with {status}");
    println!(
        "cargo:rustc-link-arg-bin=customize-windows={}",
        resource.display()
    );
}
