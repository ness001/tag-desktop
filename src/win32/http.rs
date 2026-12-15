use std::io;
use windows::{
    core::PCWSTR,
    Win32::{
        Networking::WinHttp::{
            WinHttpCloseHandle, WinHttpConnect, WinHttpCrackUrl, WinHttpOpen, WinHttpOpenRequest,
            WinHttpQueryDataAvailable, WinHttpQueryHeaders, WinHttpReadData,
            WinHttpReceiveResponse, WinHttpSendRequest, URL_COMPONENTS,
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_FLAG_SECURE, WINHTTP_QUERY_FLAG_NUMBER,
            WINHTTP_QUERY_STATUS_CODE,
        },
        Security::Cryptography::{
            BCryptCloseAlgorithmProvider, BCryptCreateHash, BCryptDestroyHash, BCryptFinishHash,
            BCryptHashData, BCryptOpenAlgorithmProvider, BCRYPT_ALG_HANDLE, BCRYPT_HASH_HANDLE,
            BCRYPT_OPEN_ALGORITHM_PROVIDER_FLAGS, BCRYPT_SHA256_ALGORITHM,
        },
    },
};

struct HttpHandle(*mut core::ffi::c_void);
impl Drop for HttpHandle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let _ = WinHttpCloseHandle(self.0);
            }
        }
    }
}

pub fn get_bytes(url: &str, accept: Option<&str>) -> io::Result<Vec<u8>> {
    let url_wide: Vec<u16> = url.encode_utf16().chain(Some(0)).collect();
    let mut host_buf = vec![0u16; 256];
    let mut path_buf = vec![0u16; 2048];
    let mut comps = URL_COMPONENTS {
        dwStructSize: std::mem::size_of::<URL_COMPONENTS>() as u32,
        lpszHostName: windows::core::PWSTR(host_buf.as_mut_ptr()),
        dwHostNameLength: host_buf.len() as u32,
        lpszUrlPath: windows::core::PWSTR(path_buf.as_mut_ptr()),
        dwUrlPathLength: path_buf.len() as u32,
        ..Default::default()
    };
    unsafe {
        WinHttpCrackUrl(&url_wide[..url_wide.len() - 1], 0, &mut comps).map_err(to_io)?;
    }
    let host_len = comps.dwHostNameLength as usize;
    host_buf.truncate(host_len);
    host_buf.push(0);
    let path_len = comps.dwUrlPathLength as usize;
    path_buf.truncate(path_len);
    path_buf.push(0);

    let agent: Vec<u16> = format!("tag-desktop/{}\0", env!("APP_VERSION"))
        .encode_utf16()
        .collect();
    let session = HttpHandle(unsafe {
        WinHttpOpen(
            PCWSTR(agent.as_ptr()),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        )
    });
    if session.0.is_null() {
        return Err(io::Error::last_os_error());
    }

    let connect =
        HttpHandle(unsafe { WinHttpConnect(session.0, PCWSTR(host_buf.as_ptr()), comps.nPort, 0) });
    if connect.0.is_null() {
        return Err(io::Error::last_os_error());
    }

    let verb: Vec<u16> = "GET\0".encode_utf16().collect();
    let flags = if comps.nScheme.0 == 2 {
        WINHTTP_FLAG_SECURE
    } else {
        Default::default()
    };
    let request = HttpHandle(unsafe {
        WinHttpOpenRequest(
            connect.0,
            PCWSTR(verb.as_ptr()),
            PCWSTR(path_buf.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            flags,
        )
    });
    if request.0.is_null() {
        return Err(io::Error::last_os_error());
    }

    let headers_wide: Option<Vec<u16>> =
        accept.map(|value| format!("Accept: {value}\r\n\0").encode_utf16().collect());
    let headers_slice = headers_wide.as_deref().map(|h| &h[..h.len() - 1]);
    unsafe {
        WinHttpSendRequest(request.0, headers_slice, None, 0, 0, 0).map_err(to_io)?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut()).map_err(to_io)?;
    }

    let mut status_code: u32 = 0;
    let mut status_len = std::mem::size_of::<u32>() as u32;
    unsafe {
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some((&mut status_code as *mut u32).cast()),
            &mut status_len,
            std::ptr::null_mut(),
        )
        .map_err(to_io)?;
    }
    if !(200..300).contains(&status_code) {
        return Err(io::Error::other(format!("HTTP {status_code}")));
    }

    let mut body = Vec::new();
    loop {
        let mut available: u32 = 0;
        unsafe { WinHttpQueryDataAvailable(request.0, &mut available) }.map_err(to_io)?;
        if available == 0 {
            break;
        }
        let start = body.len();
        body.resize(start + available as usize, 0);
        let mut read: u32 = 0;
        unsafe {
            WinHttpReadData(
                request.0,
                body[start..].as_mut_ptr().cast(),
                available,
                &mut read,
            )
        }
        .map_err(to_io)?;
        body.truncate(start + read as usize);
        if read == 0 {
            break;
        }
    }
    Ok(body)
}

pub fn sha256_hex(data: &[u8]) -> io::Result<String> {
    let mut alg = BCRYPT_ALG_HANDLE::default();
    let status = unsafe {
        BCryptOpenAlgorithmProvider(
            &mut alg,
            BCRYPT_SHA256_ALGORITHM,
            None,
            BCRYPT_OPEN_ALGORITHM_PROVIDER_FLAGS(0),
        )
    };
    if status.is_err() {
        return Err(io::Error::other(format!(
            "BCryptOpenAlgorithmProvider failed: {:?}",
            status
        )));
    }
    let result = (|| {
        let mut hash = BCRYPT_HASH_HANDLE::default();
        let status = unsafe { BCryptCreateHash(alg, &mut hash, None, None, 0) };
        if status.is_err() {
            return Err(io::Error::other(format!(
                "BCryptCreateHash failed: {:?}",
                status
            )));
        }
        let finish = (|| {
            let status = unsafe { BCryptHashData(hash, data, 0) };
            if status.is_err() {
                return Err(io::Error::other(format!(
                    "BCryptHashData failed: {:?}",
                    status
                )));
            }
            let mut digest = [0u8; 32];
            let status = unsafe { BCryptFinishHash(hash, &mut digest, 0) };
            if status.is_err() {
                return Err(io::Error::other(format!(
                    "BCryptFinishHash failed: {:?}",
                    status
                )));
            }
            Ok(digest
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>())
        })();
        unsafe {
            let _ = BCryptDestroyHash(hash);
        }
        finish
    })();
    unsafe {
        let _ = BCryptCloseAlgorithmProvider(alg, 0);
    }
    result
}

fn to_io(error: windows::core::Error) -> io::Error {
    io::Error::other(error.to_string())
}

#[cfg(test)]
mod tests {
    use super::sha256_hex;

    #[test]
    fn computes_known_sha256_digest() {
        assert_eq!(
            sha256_hex(b"hello world").unwrap(),
            "b94d27b9934d3e08a52e52d7da7dabfac484efe37a5380ee9088f7ace2efcde9"
        );
    }
}
