//! Windows Sparse Package / MSIX Package Identity runtime detection & registration helper.
//!
//! Enables Milu Deer's **two-tier** Windows Explorer integration:
//! - **Tier 1 (Unpackaged / Dev / Standard Installer)**: `CfApi` + `StorageProviderSyncRootManager`
//!   works out-of-the-box without Package Identity.
//! - **Tier 2 (Packaged / Sparse Package / MSIX)**: When running with Package Identity (either
//!   installed via MSIX or attached via a signed Sparse Package `.msix`), Explorer activates the
//!   Win11 top-level "Milu Deer" context menu (`IExplorerCommand`) and custom "Status" column
//!   properties (`IStorageProviderItemPropertySource`).

use std::path::Path;

/// Detected Windows MSIX / Sparse Package identity state for the current process.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PackageIdentityStatus {
    /// Current process has a valid Windows Package Identity (MSIX or attached Sparse Package).
    Packaged { full_name: String },
    /// Standard unpackaged desktop Win32 process (Tier 1 CfApi mode).
    Unpackaged,
    /// Non-Windows operating system.
    Unsupported,
}

/// Outcome of attempting to attach a Sparse Package `.msix` at runtime.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SparsePackageOutcome {
    /// Process already runs with Package Identity; no action needed.
    AlreadyPackaged { full_name: String },
    /// Sparse Package `.msix` was newly registered for `external_location`.
    Registered,
    /// No Sparse Package `.msix` present on disk; continuing gracefully in Tier 1 unpackaged mode.
    PackageFileMissing,
    /// Non-Windows operating system.
    Unsupported,
}

/// Detects whether the current process is executing with a Windows Package Identity.
pub fn detect_package_identity() -> PackageIdentityStatus {
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::{
            APPMODEL_ERROR_NO_PACKAGE, ERROR_INSUFFICIENT_BUFFER, ERROR_SUCCESS,
        };
        use windows::Win32::Storage::Packaging::Appx::GetCurrentPackageFullName;
        use windows::core::PWSTR;

        let mut len: u32 = 0;
        let first = unsafe { GetCurrentPackageFullName(&mut len, None) };
        if first == APPMODEL_ERROR_NO_PACKAGE {
            return PackageIdentityStatus::Unpackaged;
        }
        if first != ERROR_INSUFFICIENT_BUFFER || len == 0 {
            return PackageIdentityStatus::Unpackaged;
        }
        let mut buf = vec![0u16; len as usize];
        let second =
            unsafe { GetCurrentPackageFullName(&mut len, Some(PWSTR(buf.as_mut_ptr()))) };
        if second != ERROR_SUCCESS {
            return PackageIdentityStatus::Unpackaged;
        }
        let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        let full_name = String::from_utf16_lossy(&buf[..end]);
        PackageIdentityStatus::Packaged { full_name }
    }
    #[cfg(not(windows))]
    {
        PackageIdentityStatus::Unsupported
    }
}

/// Ensures the signed Sparse Package `.msix` at `msix_path` is registered with
/// `external_location` (typically the directory containing `milu-deer.exe` and
/// `milu_deer_shell_ext.dll`).
///
/// Degrades gracefully when `msix_path` does not exist so unpackaged development builds keep
/// working seamlessly in Tier 1 CfApi mode.
pub fn ensure_sparse_package_registered(
    msix_path: &Path,
    external_location: &Path,
) -> Result<SparsePackageOutcome, String> {
    match detect_package_identity() {
        PackageIdentityStatus::Packaged { full_name } => {
            return Ok(SparsePackageOutcome::AlreadyPackaged { full_name });
        }
        PackageIdentityStatus::Unsupported => {
            return Ok(SparsePackageOutcome::Unsupported);
        }
        PackageIdentityStatus::Unpackaged => {}
    }

    if !msix_path.is_file() {
        return Ok(SparsePackageOutcome::PackageFileMissing);
    }

    #[cfg(windows)]
    {
        use windows::Foundation::Uri;
        use windows::Management::Deployment::{AddPackageOptions, PackageManager};
        use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
        use windows::core::HSTRING;

        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }

        let pkg_uri = path_to_file_uri(msix_path)?;
        let ext_uri = path_to_file_uri(external_location)?;

        let options = AddPackageOptions::new().map_err(|e| format!("AddPackageOptions 失败: {e}"))?;
        options
            .SetExternalLocationUri(&Uri::CreateUri(&HSTRING::from(&ext_uri)).map_err(|e| {
                format!("创建 ExternalLocationUri 失败 ({ext_uri}): {e}")
            })?)
            .map_err(|e| format!("设置 ExternalLocationUri 失败: {e}"))?;
        let _ = options.SetAllowUnsigned(false);

        let manager = PackageManager::new().map_err(|e| format!("创建 PackageManager 失败: {e}"))?;
        let uri = Uri::CreateUri(&HSTRING::from(&pkg_uri))
            .map_err(|e| format!("创建 Sparse Package URI 失败 ({pkg_uri}): {e}"))?;

        let result = manager
            .AddPackageByUriAsync(&uri, &options)
            .map_err(|e| format!("调用 AddPackageByUriAsync 失败: {e}"))?
            .join()
            .map_err(|e| format!("注册 Sparse Package 失败: {e}"))?;

        if let Ok(ext_err) = result.ExtendedErrorCode() {
            if ext_err.is_err() {
                let text = result.ErrorText().map(|h| h.to_string()).unwrap_or_default();
                return Err(format!("Sparse Package 注册返回错误 ({ext_err:?}): {text}"));
            }
        }
        Ok(SparsePackageOutcome::Registered)
    }

    #[cfg(not(windows))]
    {
        let _ = external_location;
        Ok(SparsePackageOutcome::Unsupported)
    }
}

/// Converts a local filesystem path into a valid `file:///` URI for WinRT `Uri::CreateUri`.
pub fn path_to_file_uri(path: &Path) -> Result<String, String> {
    let abs = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map_err(|e| format!("获取当前目录失败: {e}"))?
            .join(path)
    };
    let raw = abs.to_string_lossy().replace('\\', "/");
    let stripped = raw.strip_prefix("//?/").unwrap_or(&raw);
    let trimmed = stripped.trim_start_matches('/');
    Ok(format!("file:///{trimmed}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn formats_file_uri_for_windows_and_posix_paths() {
        let uri = path_to_file_uri(Path::new(r"C:\Program Files\MiluDeer\sparse.msix"))
            .expect("uri formats");
        assert_eq!(uri, "file:///C:/Program Files/MiluDeer/sparse.msix");
    }

    #[test]
    fn missing_sparse_package_degrades_gracefully_without_error() {
        let missing = PathBuf::from(r"C:\non_existent_milu_deer_dir\milu_deer_sparse.msix");
        let ext = std::env::temp_dir();
        let outcome = ensure_sparse_package_registered(&missing, &ext)
            .expect("missing msix should degrade cleanly");
        assert!(matches!(
            outcome,
            SparsePackageOutcome::PackageFileMissing
                | SparsePackageOutcome::AlreadyPackaged { .. }
                | SparsePackageOutcome::Unsupported
        ));
    }

    #[test]
    fn detects_package_identity_without_panicking() {
        let status = detect_package_identity();
        #[cfg(windows)]
        assert!(matches!(
            status,
            PackageIdentityStatus::Unpackaged | PackageIdentityStatus::Packaged { .. }
        ));
        #[cfg(not(windows))]
        assert_eq!(status, PackageIdentityStatus::Unsupported);
    }
}
