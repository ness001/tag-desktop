use std::{
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
    process::Command,
};

use flate2::read::DeflateDecoder;

const RELEASES_API_URL: &str = "https://api.github.com/repos/ness001/tag-desktop/releases/latest";

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReleaseInfo {
    pub version: String,
    pub zip_url: String,
    pub sha256_url: Option<String>,
}

pub fn current_version() -> &'static str {
    env!("APP_VERSION")
}

pub fn auto_check_enabled() -> bool {
    env!("AUTO_UPDATE_CHECK") == "1"
}

pub fn check_latest_release() -> io::Result<Option<ReleaseInfo>> {
    let body =
        crate::win32::http::get_bytes(RELEASES_API_URL, Some("application/vnd.github+json"))?;
    let text = String::from_utf8(body)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    let release = parse_release_json(&text)?;
    if is_newer_version(current_version(), &release.version) {
        Ok(Some(release))
    } else {
        Ok(None)
    }
}

pub fn download_and_prepare_update(release: &ReleaseInfo) -> io::Result<PathBuf> {
    let zip_bytes = crate::win32::http::get_bytes(&release.zip_url, None)?;
    if let Some(sha_url) = &release.sha256_url {
        let sha_bytes = crate::win32::http::get_bytes(sha_url, None)?;
        let sha_text = String::from_utf8(sha_bytes)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        let expected = parse_sha256_line(&sha_text)?;
        let actual = crate::win32::http::sha256_hex(&zip_bytes)?;
        if !actual.eq_ignore_ascii_case(&expected) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "SHA-256 checksum mismatch for downloaded release archive",
            ));
        }
    }

    let exe_bytes = extract_exe_from_zip(&zip_bytes, "tag-desktop.exe")?;
    let dir = std::env::temp_dir().join("tag-desktop-update");
    fs::create_dir_all(&dir)?;
    let staged = dir.join(format!("tag-desktop-{}.exe", release.version));
    fs::write(&staged, exe_bytes)?;
    Ok(staged)
}

pub fn launch_updater(staged_exe: &Path) -> io::Result<()> {
    let current_exe = std::env::current_exe()?;
    let pid = std::process::id();
    Command::new(staged_exe)
        .arg("--apply-update")
        .arg(pid.to_string())
        .arg(&current_exe)
        .spawn()?;
    Ok(())
}

pub fn handle_apply_update_cli() -> io::Result<bool> {
    let mut args = std::env::args_os();
    let _self_path = args.next();
    let Some(flag) = args.next() else {
        return Ok(false);
    };
    if flag != "--apply-update" {
        return Ok(false);
    }
    let pid: u32 = args
        .next()
        .and_then(|value| value.to_str().and_then(|s| s.parse().ok()))
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "missing parent PID"))?;
    let target = PathBuf::from(
        args.next()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "missing target path"))?,
    );

    crate::win32::wait_for_process_exit(pid, 15_000);

    let staged = std::env::current_exe()?;
    let mut last_error = None;
    for _ in 0..20 {
        match fs::copy(&staged, &target) {
            Ok(_) => {
                last_error = None;
                break;
            }
            Err(error) => {
                last_error = Some(error);
                std::thread::sleep(std::time::Duration::from_millis(150));
            }
        }
    }
    if let Some(error) = last_error {
        return Err(error);
    }

    let _ = Command::new(&target).spawn()?;
    Ok(true)
}

fn parse_semver(value: &str) -> Option<(u64, u64, u64)> {
    let trimmed = value.trim().trim_start_matches('v');
    let mut parts = trimmed.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next()?.split('-').next()?.parse().ok()?;
    Some((major, minor, patch))
}

pub fn is_newer_version(current: &str, candidate: &str) -> bool {
    match (parse_semver(current), parse_semver(candidate)) {
        (Some(cur), Some(cand)) => cand > cur,
        _ => false,
    }
}

fn parse_sha256_line(text: &str) -> io::Result<String> {
    let token = text
        .split_whitespace()
        .next()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "empty sha256 file"))?;
    if token.len() != 64 || !token.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid sha256 digest",
        ));
    }
    Ok(token.to_ascii_lowercase())
}

fn parse_release_json(json: &str) -> io::Result<ReleaseInfo> {
    let tag_name = find_json_string(json, "tag_name")
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "missing tag_name"))?;
    let version = tag_name.trim_start_matches('v').to_owned();
    let urls = find_all_json_strings(json, "browser_download_url");
    let zip_url = urls
        .iter()
        .find(|url| url.ends_with(".zip"))
        .cloned()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "missing .zip asset"))?;
    let sha256_url = urls
        .iter()
        .find(|url| url.ends_with(".zip.sha256"))
        .cloned();
    Ok(ReleaseInfo {
        version,
        zip_url,
        sha256_url,
    })
}

fn find_json_string(json: &str, key: &str) -> Option<String> {
    find_all_json_strings(json, key).into_iter().next()
}

fn find_all_json_strings(json: &str, key: &str) -> Vec<String> {
    let needle = format!("\"{key}\"");
    let bytes = json.as_bytes();
    let mut results = Vec::new();
    let mut pos = 0;
    while let Some(rel) = json[pos..].find(&needle) {
        let mut idx = pos + rel + needle.len();
        while idx < bytes.len() && bytes[idx].is_ascii_whitespace() {
            idx += 1;
        }
        if idx >= bytes.len() || bytes[idx] != b':' {
            pos = idx;
            continue;
        }
        idx += 1;
        while idx < bytes.len() && bytes[idx].is_ascii_whitespace() {
            idx += 1;
        }
        if idx >= bytes.len() || bytes[idx] != b'"' {
            pos = idx;
            continue;
        }
        idx += 1;
        let mut out = String::new();
        let mut escaped = false;
        while idx < bytes.len() {
            let b = bytes[idx];
            idx += 1;
            if escaped {
                match b {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    _ => out.push(b as char),
                }
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                results.push(out);
                break;
            } else {
                out.push(b as char);
            }
        }
        pos = idx;
    }
    results
}

fn extract_exe_from_zip(data: &[u8], target_name: &str) -> io::Result<Vec<u8>> {
    // Locate End of Central Directory (EOCD) record (signature 0x06054b50).
    let min_eocd = 22usize;
    if data.len() < min_eocd {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "zip archive is too small",
        ));
    }
    let search_start = data.len().saturating_sub(65_557);
    let mut eocd_pos = None;
    for i in (search_start..=data.len() - min_eocd).rev() {
        if &data[i..i + 4] == b"PK\x05\x06" {
            eocd_pos = Some(i);
            break;
        }
    }
    let eocd = eocd_pos
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "missing zip EOCD signature"))?;
    let total_entries = u16::from_le_bytes([data[eocd + 10], data[eocd + 11]]) as usize;
    let cd_offset = u32::from_le_bytes([
        data[eocd + 16],
        data[eocd + 17],
        data[eocd + 18],
        data[eocd + 19],
    ]) as usize;

    let mut cursor = cd_offset;
    for _ in 0..total_entries {
        if cursor + 46 > data.len() || &data[cursor..cursor + 4] != b"PK\x01\x02" {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "invalid zip central directory header",
            ));
        }
        let method = u16::from_le_bytes([data[cursor + 10], data[cursor + 11]]);
        let comp_size = u32::from_le_bytes([
            data[cursor + 20],
            data[cursor + 21],
            data[cursor + 22],
            data[cursor + 23],
        ]) as usize;
        let name_len = u16::from_le_bytes([data[cursor + 28], data[cursor + 29]]) as usize;
        let extra_len = u16::from_le_bytes([data[cursor + 30], data[cursor + 31]]) as usize;
        let comment_len = u16::from_le_bytes([data[cursor + 32], data[cursor + 33]]) as usize;
        let local_offset = u32::from_le_bytes([
            data[cursor + 42],
            data[cursor + 43],
            data[cursor + 44],
            data[cursor + 45],
        ]) as usize;
        if cursor + 46 + name_len > data.len() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "truncated zip entry name",
            ));
        }
        let name =
            std::str::from_utf8(&data[cursor + 46..cursor + 46 + name_len]).unwrap_or_default();
        cursor += 46 + name_len + extra_len + comment_len;

        if name == target_name {
            if local_offset + 30 > data.len()
                || &data[local_offset..local_offset + 4] != b"PK\x03\x04"
            {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "invalid zip local file header",
                ));
            }
            let local_name_len =
                u16::from_le_bytes([data[local_offset + 26], data[local_offset + 27]]) as usize;
            let local_extra_len =
                u16::from_le_bytes([data[local_offset + 28], data[local_offset + 29]]) as usize;
            let payload_start = local_offset + 30 + local_name_len + local_extra_len;
            let payload_end = payload_start + comp_size;
            if payload_end > data.len() {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "truncated zip payload",
                ));
            }
            let compressed = &data[payload_start..payload_end];
            return match method {
                0 => Ok(compressed.to_vec()),
                8 => {
                    let mut decoder = DeflateDecoder::new(compressed);
                    let mut out = Vec::new();
                    decoder.read_to_end(&mut out)?;
                    Ok(out)
                }
                _ => Err(io::Error::new(
                    io::ErrorKind::Unsupported,
                    format!("unsupported zip compression method: {method}"),
                )),
            };
        }
    }

    Err(io::Error::new(
        io::ErrorKind::NotFound,
        format!("{target_name} not found in zip archive"),
    ))
}

#[cfg(test)]
mod tests {
    use super::{extract_exe_from_zip, is_newer_version, parse_release_json, parse_sha256_line};
    use flate2::{write::DeflateEncoder, Compression};
    use std::io::Write;

    #[test]
    fn compares_semver_strings() {
        assert!(is_newer_version("0.1.0", "0.1.1"));
        assert!(is_newer_version("0.1.9", "0.2.0"));
        assert!(is_newer_version("v0.1.0", "v1.0.0"));
        assert!(!is_newer_version("0.1.1", "0.1.1"));
        assert!(!is_newer_version("0.2.0", "0.1.9"));
    }

    #[test]
    fn parses_github_release_json() {
        let sample = r#"{
            "tag_name": "v0.1.3",
            "assets": [
                {"name": "tag-desktop-v0.1.3-windows-x64.zip", "browser_download_url": "https://example.com/a.zip"},
                {"name": "tag-desktop-v0.1.3-windows-x64.zip.sha256", "browser_download_url": "https://example.com/a.zip.sha256"}
            ]
        }"#;
        let info = parse_release_json(sample).unwrap();
        assert_eq!(info.version, "0.1.3");
        assert_eq!(info.zip_url, "https://example.com/a.zip");
        assert_eq!(
            info.sha256_url.as_deref(),
            Some("https://example.com/a.zip.sha256")
        );
    }

    #[test]
    fn parses_sha256_checksum_file() {
        let digest = "a".repeat(64);
        let parsed = parse_sha256_line(&format!("{digest}  tag-desktop.zip\n")).unwrap();
        assert_eq!(parsed, digest);
        assert!(parse_sha256_line("short").is_err());
    }

    #[test]
    fn extracts_deflated_entry_from_zip() {
        let payload = b"MZ-fake-tag-desktop-binary-content";
        let mut encoder = DeflateEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(payload).unwrap();
        let compressed = encoder.finish().unwrap();
        let name = b"tag-desktop.exe";

        let mut zip = Vec::new();
        // Local file header
        zip.extend_from_slice(b"PK\x03\x04");
        zip.extend_from_slice(&20u16.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&8u16.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&0u32.to_le_bytes());
        zip.extend_from_slice(&(compressed.len() as u32).to_le_bytes());
        zip.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        zip.extend_from_slice(&(name.len() as u16).to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(name);
        zip.extend_from_slice(&compressed);

        let cd_offset = zip.len() as u32;
        // Central directory header
        zip.extend_from_slice(b"PK\x01\x02");
        zip.extend_from_slice(&20u16.to_le_bytes());
        zip.extend_from_slice(&20u16.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&8u16.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&0u32.to_le_bytes());
        zip.extend_from_slice(&(compressed.len() as u32).to_le_bytes());
        zip.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        zip.extend_from_slice(&(name.len() as u16).to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&0u32.to_le_bytes());
        zip.extend_from_slice(&0u32.to_le_bytes());
        zip.extend_from_slice(name);
        let cd_size = zip.len() as u32 - cd_offset;

        // EOCD
        zip.extend_from_slice(b"PK\x05\x06");
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&1u16.to_le_bytes());
        zip.extend_from_slice(&1u16.to_le_bytes());
        zip.extend_from_slice(&cd_size.to_le_bytes());
        zip.extend_from_slice(&cd_offset.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());

        let extracted = extract_exe_from_zip(&zip, "tag-desktop.exe").unwrap();
        assert_eq!(extracted, payload);
    }
}
