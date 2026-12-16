use std::{env, fs, path::PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/app.ico");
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
    let manifest = out.join("tag-desktop.manifest");
    fs::write(&manifest, r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <assemblyIdentity version="1.0.0.0" processorArchitecture="*" name="TagDesktop" type="win32"/>
  <description>Tag Desktop</description>
  <dependency><dependentAssembly><assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/></dependentAssembly></dependency>
  <application xmlns="urn:schemas-microsoft-com:asm.v3"><windowsSettings><dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">true/pm</dpiAware><dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness></windowsSettings></application>
</assembly>"#).expect("write DPI manifest");
    let mut resource = winres::WindowsResource::new();
    resource.set_icon("assets/app.ico");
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
