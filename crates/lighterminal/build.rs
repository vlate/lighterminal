//! 将应用图标嵌入 Windows 可执行文件。

#[path = "../winc/build_icon.rs"]
mod build_icon;

use std::env::{self, var};
use std::path::PathBuf;
use std::process::Command;

const ICON_GROUP: u16 = 1;
const ICON: &str = "../winc-app/assets/winc.ico";

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../winc/build_icon.rs");
    println!("cargo:rerun-if-changed={ICON}");
    println!("cargo:rerun-if-env-changed=WINDRES");

    if var("CARGO_CFG_TARGET_OS").as_deref().ok() != Some("windows") {
        return;
    }

    let manifest = PathBuf::from(var("CARGO_MANIFEST_DIR").expect("Cargo sets the manifest path"));
    let icon = manifest.join(ICON);
    let out = PathBuf::from(var("OUT_DIR").expect("Cargo sets OUT_DIR"));
    match var("CARGO_CFG_TARGET_ENV").as_deref() {
        Ok("msvc") => {
            let bytes = std::fs::read(icon).expect("read app icon");
            let resources = build_icon::icon_resources(&bytes, ICON_GROUP).expect("parse app icon");
            let path = out.join("lighterminal.res");
            std::fs::write(&path, resources).expect("write Windows resources");
            println!("cargo:rustc-link-arg-bin=lighterminal={}", path.display());
        }
        Ok("gnu") => {
            let arch = var("CARGO_CFG_TARGET_ARCH").expect("Cargo sets the target architecture");
            let (windres_target, default_windres) = match arch.as_str() {
                "x86_64" => ("pe-x86-64", "x86_64-w64-mingw32-windres"),
                "x86" => ("pe-i386", "i686-w64-mingw32-windres"),
                "aarch64" => ("pe-aarch64-little", "aarch64-w64-mingw32-windres"),
                _ => panic!("unsupported Windows GNU architecture for icon resources: {arch}"),
            };
            let windres = env::var_os("WINDRES").unwrap_or_else(|| default_windres.into());
            let resource_script = out.join("lighterminal.rc");
            let resource_object = out.join("lighterminal-icon.o");
            let icon = icon
                .to_string_lossy()
                .replace('\\', "\\\\")
                .replace('"', "\\\"");
            std::fs::write(&resource_script, format!("{ICON_GROUP} ICON \"{icon}\"\n"))
                .expect("write Windows icon resource script");
            let status = Command::new(windres)
                .args(["-F", windres_target, "-i"])
                .arg(&resource_script)
                .arg("-o")
                .arg(&resource_object)
                .args(["-O", "coff"])
                .status()
                .expect("start windres to compile the Windows icon");
            assert!(
                status.success(),
                "windres failed to compile the Windows icon"
            );
            println!(
                "cargo:rustc-link-arg-bin=lighterminal={}",
                resource_object.display()
            );
        }
        _ => {}
    }
}
