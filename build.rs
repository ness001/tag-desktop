use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/app.ico");
    println!("cargo:rerun-if-env-changed=TAG_DESKTOP_VERSION");
    for git_path in [".git/HEAD", ".git/refs/tags", ".git/packed-refs"] {
        if Path::new(git_path).exists() {
            println!("cargo:rerun-if-changed={git_path}");
        }
    }
    let is_release_build = env::var("TAG_DESKTOP_VERSION")
        .ok()
        .is_some_and(|value| !value.trim().is_empty());
    let raw_version = env::var("TAG_DESKTOP_VERSION")
        .ok()
        .map(|value| value.trim().trim_start_matches('v').to_owned())
        .filter(|value| !value.is_empty())
        .or_else(latest_git_tag_version)
        .unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_owned());
    println!("cargo:rustc-env=APP_VERSION={raw_version}");
    println!(
        "cargo:rustc-env=AUTO_UPDATE_CHECK={}",
        if is_release_build { "1" } else { "0" }
    );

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

fn latest_git_tag_version() -> Option<String> {
    let output = Command::new("git")
        .args(["tag", "--list", "v*.*.*"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let stdout = String::from_utf8(output.stdout).ok()?;
    let (major, minor, patch) = stdout.lines().filter_map(parse_semver_triple).max()?;
    Some(format!("{major}.{minor}.{patch}"))
}

fn parse_semver_triple(tag: &str) -> Option<(u64, u64, u64)> {
    let trimmed = tag.trim().strip_prefix('v')?;
    let mut parts = trimmed.split('.');
    let major = parse_canonical_u64(parts.next()?)?;
    let minor = parse_canonical_u64(parts.next()?)?;
    let patch = parse_canonical_u64(parts.next()?)?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

fn parse_canonical_u64(part: &str) -> Option<u64> {
    if part.is_empty()
        || !part.bytes().all(|b| b.is_ascii_digit())
        || (part.len() > 1 && part.starts_with('0'))
    {
        return None;
    }
    part.parse().ok()
}

fn parse_version_u64(version: &str) -> Option<u64> {
    let mut parts = version.split('.').map(|part| part.parse::<u16>().ok());
    let major = parts.next()?? as u64;
    let minor = parts.next()?? as u64;
    let patch = parts.next()?? as u64;
    let build = parts.next().and_then(|part| part).unwrap_or(0) as u64;
    Some((major << 48) | (minor << 32) | (patch << 16) | build)
}
