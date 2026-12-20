//! Identifies background desktop indexers, antivirus scanners, and thumbnailers by caller PID
//! so Linux FUSE3 and Windows CfApi on-demand cloud placeholders are not accidentally hydrated
//! when browsing folders.

/// Process names that scan directories in the background and should never trigger
/// on-demand cloud downloads (covers both Linux desktop indexers and Windows Search / Defender).
const BLOCKED_BACKGROUND_COMMS: &[&str] = &[
    // KDE Baloo & thumbnailers
    "baloo_file",
    "baloo_file_extractor",
    "baloorunner",
    "kio_thumbnail",
    // GNOME Tracker / LocalSearch & thumbnailers
    "tracker-extract",
    "tracker-miner-f",
    "tracker-miner-fs",
    "tracker-miner-fs-3",
    "localsearch-3",
    "tumblerd",
    "gdk-pixbuf-thum",
    "gdk-pixbuf-thumbnailer",
    "evince-thumbnai",
    "evince-thumbnailer",
    "ffmpegthumbnail",
    "ffmpegthumbnailer",
    "totem-video-thu",
    "totem-video-thumbnailer",
    // Generic Linux indexers
    "updatedb",
    "plocate",
    "mlocate",
    "recollindex",
    // Windows Search indexer & Defender / servicing background scanners
    "SearchProtocolHost.exe",
    "SearchIndexer.exe",
    "SearchFilterHost.exe",
    "MsMpEng.exe",
    "MpCmdRun.exe",
    "NisSrv.exe",
    "TiWorker.exe",
    "CompatTelRunner.exe",
];

/// Evaluates a `(comm, cmdline)` pair to determine whether this caller should be
/// prevented from triggering automatic hydration of a `CloudOnly` placeholder.
///
/// Accepts either a bare executable name (`SearchProtocolHost.exe`, `baloo_file`) or
/// a full path (`C:\Windows\System32\SearchProtocolHost.exe`).
pub fn is_background_indexer_or_thumbnailer(comm: &str, cmdline: &str) -> bool {
    let trimmed = comm.trim();
    if trimmed.is_empty() {
        return false;
    }
    let clean_comm = trimmed
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(trimmed)
        .trim();
    if clean_comm.is_empty() {
        return false;
    }

    if BLOCKED_BACKGROUND_COMMS
        .iter()
        .any(|blocked| clean_comm.eq_ignore_ascii_case(blocked))
    {
        return true;
    }

    if clean_comm.starts_with("glycin-") {
        return true;
    }

    // KDE Plasma 6 runs both thumbnail previews and normal file operations inside `kioworker`.
    // Only block `kioworker` instances loaded with the thumbnail worker plugin!
    if clean_comm == "kioworker" && cmdline.to_ascii_lowercase().contains("thumbnail") {
        return true;
    }

    false
}

/// Inspects `/proc/<pid>/comm` and `/proc/<pid>/cmdline` on Linux to decide if
/// automatic on-demand hydration should be blocked for `pid`.
#[cfg(target_os = "linux")]
pub fn should_block_hydration_for_pid(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    let comm_path = format!("/proc/{pid}/comm");
    let Ok(comm) = std::fs::read_to_string(comm_path) else {
        return false;
    };
    let cmdline_path = format!("/proc/{pid}/cmdline");
    let cmdline = std::fs::read(cmdline_path)
        .map(|bytes| {
            bytes
                .into_iter()
                .map(|b| if b == 0 { b' ' } else { b })
                .collect::<Vec<u8>>()
        })
        .ok()
        .and_then(|v| String::from_utf8(v).ok())
        .unwrap_or_default();
    is_background_indexer_or_thumbnailer(&comm, &cmdline)
}

/// Resolves the caller process image path on Windows using `QueryFullProcessImageNameW`
/// to prevent Windows Search / Defender background scans from hydrating cloud placeholders.
#[cfg(windows)]
pub fn should_block_hydration_for_pid(pid: u32) -> bool {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
        QueryFullProcessImageNameW,
    };
    use windows::core::PWSTR;

    if pid == 0 {
        return false;
    }
    unsafe {
        let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return false;
        };
        let mut buf = [0u16; 512];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
        .is_ok();
        let _ = CloseHandle(handle);
        if !ok || len == 0 {
            return false;
        }
        let image_path = String::from_utf16_lossy(&buf[..len as usize]);
        is_background_indexer_or_thumbnailer(&image_path, &image_path)
    }
}

#[cfg(not(any(target_os = "linux", windows)))]
pub fn should_block_hydration_for_pid(_pid: u32) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_indexers_and_thumbnailers_but_allows_user_apps_and_kio_file_worker() {
        assert!(is_background_indexer_or_thumbnailer(
            "baloo_file_extractor\n",
            "/usr/lib/kf6/baloo_file_extractor"
        ));
        assert!(is_background_indexer_or_thumbnailer(
            "tracker-extract",
            "/usr/libexec/tracker-extract-3"
        ));
        assert!(is_background_indexer_or_thumbnailer(
            "kioworker",
            "/usr/lib/kf6/kioworker /usr/lib/qt6/plugins/kf6/kio/thumbnail.so thumbnail"
        ));
        assert!(is_background_indexer_or_thumbnailer(
            "glycin-image-rs",
            "/usr/lib/glycin-loaders/1+/glycin-image-rs"
        ));

        // Windows background indexers & Defender
        assert!(is_background_indexer_or_thumbnailer(
            r"C:\Windows\System32\SearchProtocolHost.exe",
            ""
        ));
        assert!(is_background_indexer_or_thumbnailer(
            r"C:\ProgramData\Microsoft\Windows Defender\Platform\MsMpEng.exe",
            ""
        ));
        assert!(is_background_indexer_or_thumbnailer("searchindexer.exe", ""));

        // Real user copy/open in Dolphin or Windows apps -> MUST be allowed
        assert!(!is_background_indexer_or_thumbnailer(
            "kioworker",
            "/usr/lib/kf6/kioworker /usr/lib/qt6/plugins/kf6/kio/kio_file.so file"
        ));
        assert!(!is_background_indexer_or_thumbnailer(
            r"C:\Windows\explorer.exe",
            ""
        ));
        assert!(!is_background_indexer_or_thumbnailer(
            r"C:\Windows\System32\notepad.exe",
            ""
        ));
        assert!(!is_background_indexer_or_thumbnailer("kate", "/usr/bin/kate doc.txt"));
        assert!(!is_background_indexer_or_thumbnailer("cat", "cat report.txt"));
    }
}
