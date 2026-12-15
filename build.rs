use std::{env, fs, path::PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=TAG_DESKTOP_VERSION");
    let raw_version = env::var("TAG_DESKTOP_VERSION")
        .ok()
        .map(|value| value.trim().trim_start_matches('v').to_owned())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_owned());
    println!("cargo:rustc-env=APP_VERSION={raw_version}");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let out = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR"));
    let icon = out.join("default.ico");
    fs::write(&icon, make_icon()).expect("write fallback icon");
    let manifest = out.join("tag-desktop.manifest");
    fs::write(&manifest, r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <assemblyIdentity version="1.0.0.0" processorArchitecture="*" name="TagDesktop" type="win32"/>
  <description>Tag Desktop</description>
  <dependency><dependentAssembly><assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/></dependentAssembly></dependency>
  <application xmlns="urn:schemas-microsoft-com:asm.v3"><windowsSettings><dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">true/pm</dpiAware><dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness></windowsSettings></application>
</assembly>"#).expect("write DPI manifest");
    let mut resource = winres::WindowsResource::new();
    resource.set_icon(icon.to_str().expect("icon path"));
    resource.set_manifest_file(manifest.to_str().expect("manifest path"));
    resource.set("FileVersion", &raw_version);
    resource.set("ProductVersion", &raw_version);
    if let Some(packed) = parse_version_u64(&raw_version) {
        resource.set_version_info(winres::VersionInfo::FILEVERSION, packed);
        resource.set_version_info(winres::VersionInfo::PRODUCTVERSION, packed);
    }
    resource.compile().expect("compile Windows resources");
}

fn parse_version_u64(version: &str) -> Option<u64> {
    let mut parts = version.split('.').map(|part| part.parse::<u16>().ok());
    let major = parts.next()?? as u64;
    let minor = parts.next()?? as u64;
    let patch = parts.next()?? as u64;
    let build = parts.next().and_then(|part| part).unwrap_or(0) as u64;
    Some((major << 48) | (minor << 32) | (patch << 16) | build)
}

fn make_icon() -> Vec<u8> {
    const SIDE: usize = 32;
    let mut data = Vec::with_capacity(22 + 40 + SIDE * SIDE * 4 + SIDE * 4);
    data.extend_from_slice(&[0, 0, 1, 0, 1, 0, 32, 32, 0, 0, 1, 0, 32, 0]);
    let image_size = (40 + SIDE * SIDE * 4 + SIDE * 4) as u32;
    data.extend_from_slice(&image_size.to_le_bytes());
    data.extend_from_slice(&22u32.to_le_bytes());
    data.extend_from_slice(&40u32.to_le_bytes());
    data.extend_from_slice(&(SIDE as i32).to_le_bytes());
    data.extend_from_slice(&((SIDE * 2) as i32).to_le_bytes());
    data.extend_from_slice(&1u16.to_le_bytes());
    data.extend_from_slice(&32u16.to_le_bytes());
    data.extend_from_slice(&[0; 24]);
    for y in (0..SIDE).rev() {
        for x in 0..SIDE {
            let edge = x < 2 || y < 2 || x >= SIDE - 2 || y >= SIDE - 2;
            data.extend_from_slice(if edge {
                &[0xEB, 0x63, 0x25, 0xFF]
            } else {
                &[0xD4, 0x8B, 0x36, 0xFF]
            });
        }
    }
    data.extend_from_slice(&[0; SIDE * 4]);
    data
}
