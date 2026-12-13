//! Identifies background Linux desktop indexers and thumbnailers by caller PID
//! so FUSE3 on-demand cloud placeholders are not accidentally hydrated when browsing folders.

/// Process short names (`/proc/<pid>/comm`) that scan directories in the background
/// and should never trigger on-demand cloud downloads.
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
    // Generic desktop indexers
    "updatedb",
    "plocate",
    "mlocate",
    "recollindex",
];

/// Evaluates a `(comm, cmdline)` pair to determine whether this caller should be
/// prevented from triggering automatic hydration of a `CloudOnly` placeholder.
pub fn is_background_indexer_or_thumbnailer(comm: &str, cmdline: &str) -> bool {
    let clean_comm = comm.trim();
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

#[cfg(not(target_os = "linux"))]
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

        // Real user copy/open in Dolphin uses kioworker with kio_file.so -> MUST be allowed
        assert!(!is_background_indexer_or_thumbnailer(
            "kioworker",
            "/usr/lib/kf6/kioworker /usr/lib/qt6/plugins/kf6/kio/kio_file.so file"
        ));
        assert!(!is_background_indexer_or_thumbnailer("kate", "/usr/bin/kate doc.txt"));
        assert!(!is_background_indexer_or_thumbnailer("cat", "cat report.txt"));
    }
}
