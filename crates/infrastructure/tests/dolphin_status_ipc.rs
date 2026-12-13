#![cfg(unix)]

use milu_deer_domain::entities::{
    CloudState, FilterRule, SyncMode, SyncTask, SyncedEntryState, TaskStatus,
};
use milu_deer_domain::ports::FileStatusPublisher;
use milu_deer_infrastructure::shell::DolphinStatusServer;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

fn unique_temp_dir(prefix: &str) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_micros() % 1_000_000_000)
        .unwrap_or(0);
    // Keep Unix socket path well below macOS's 104-byte sockaddr_un.sun_path limit
    // (std::env::temp_dir() on macOS is `/var/folders/.../T/` which is ~50 bytes alone).
    let base = if cfg!(target_os = "macos") {
        PathBuf::from("/tmp")
    } else {
        std::env::temp_dir()
    };
    let dir = base.join(format!("{prefix}_{stamp}_{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("create temp test dir");
    dir
}

fn read_line_timeout(reader: &mut BufReader<UnixStream>) -> String {
    let mut line = String::new();
    let n = reader.read_line(&mut line).expect("read IPC line");
    assert!(n > 0, "expected non-empty IPC line");
    line.trim_end_matches(['\r', '\n']).to_owned()
}

fn sample_task(id: u64, pc_path: &str, mode: SyncMode, status: TaskStatus) -> SyncTask {
    SyncTask {
        id,
        nas_acc_id: 1,
        name: format!("task-{id}"),
        address: "192.168.1.20".into(),
        conn_type: "lan".into(),
        mode,
        nas_path: "/vol1/1000/sync".into(),
        pc_path: pc_path.into(),
        status,
        open_cloud: false,
        open_mirror: false,
        filter_rule: FilterRule::default(),
        selective_paths: Vec::new(),
        sync_snapshot: Vec::new(),
        total_items: 0,
        synced_items: 0,
        error_items: 0,
        upload_speed_bps: 0,
        download_speed_bps: 0,
        last_sync_at: Some(1_700_000_000_000),
        last_error: None,
        created_at: 1_700_000_000_000,
        updated_at: 1_700_000_000_000,
    }
}

#[test]
fn dolphin_unix_socket_serves_all_mode_root_badges_and_live_pushes() {
    let tmp = unique_temp_dir("mipc");
    let sock_path = tmp.join("s.sock");
    let two_way_dir = tmp.join("TwoWaySync");
    let upload_only_dir = tmp.join("UploadOnlySync");
    let download_mirror_dir = tmp.join("DownloadMirrorSync");
    std::fs::create_dir_all(two_way_dir.join("sub")).unwrap();
    std::fs::create_dir_all(&upload_only_dir).unwrap();
    std::fs::create_dir_all(&download_mirror_dir).unwrap();

    let synced_file = two_way_dir.join("sub").join("hello.txt");
    std::fs::write(&synced_file, b"hello world").unwrap();
    let meta = std::fs::metadata(&synced_file).unwrap();
    let mtime = meta
        .modified()
        .unwrap()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;

    let ignored_file = two_way_dir.join("notes.swp");
    std::fs::write(&ignored_file, b"temp").unwrap();

    let pending_file = two_way_dir.join("new_local.txt");
    std::fs::write(&pending_file, b"untracked").unwrap();

    let upload_synced = upload_only_dir.join("pushed.txt");
    std::fs::write(&upload_synced, b"uploaded").unwrap();
    let upload_meta = std::fs::metadata(&upload_synced).unwrap();
    let upload_mtime = upload_meta
        .modified()
        .unwrap()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    let upload_pending = upload_only_dir.join("draft.txt");
    std::fs::write(&upload_pending, b"pending upload").unwrap();

    let download_extra = download_mirror_dir.join("stale_local.txt");
    std::fs::write(&download_extra, b"will be cleaned").unwrap();

    let server = DolphinStatusServer::start_at(sock_path.clone()).expect("start status server");

    let mut two_way = sample_task(
        1,
        two_way_dir.to_str().unwrap(),
        SyncMode::TwoWay,
        TaskStatus::Completed,
    );
    two_way.sync_snapshot = vec![
        SyncedEntryState {
            rel_path: "sub".into(),
            is_dir: true,
            local_size: 0,
            local_mtime: mtime,
            local_blake3: String::new(),
            remote_size: 0,
            remote_mtime: mtime,
            cloud_state: CloudState::Hydrated,
        },
        SyncedEntryState {
            rel_path: "sub/hello.txt".into(),
            is_dir: false,
            local_size: meta.len(),
            local_mtime: mtime,
            local_blake3: "hash".into(),
            remote_size: meta.len(),
            remote_mtime: mtime,
            cloud_state: CloudState::Hydrated,
        },
    ];
    let mut upload_only = sample_task(
        2,
        upload_only_dir.to_str().unwrap(),
        SyncMode::UploadOnly,
        TaskStatus::Completed,
    );
    upload_only.sync_snapshot = vec![SyncedEntryState {
        rel_path: "pushed.txt".into(),
        is_dir: false,
        local_size: upload_meta.len(),
        local_mtime: upload_mtime,
        local_blake3: "uphash".into(),
        remote_size: upload_meta.len(),
        remote_mtime: upload_mtime,
        cloud_state: CloudState::Hydrated,
    }];
    let mut download_mirror = sample_task(
        3,
        download_mirror_dir.to_str().unwrap(),
        SyncMode::DownloadOnly,
        TaskStatus::Completed,
    );
    download_mirror.open_mirror = true;

    server.sync_tasks_snapshot(&[two_way.clone(), upload_only, download_mirror]);

    // Connect a mock Dolphin KOverlayIconPlugin client
    let stream = UnixStream::connect(&sock_path).expect("connect to status socket");
    stream
        .set_read_timeout(Some(Duration::from_secs(3)))
        .unwrap();
    let mut writer = stream.try_clone().unwrap();
    let mut reader = BufReader::new(stream);

    // 1. Greeting: VERSION + REGISTER_PATH for all 3 sync roots (sorted)
    assert_eq!(read_line_timeout(&mut reader), "VERSION:1.0:milu-deer");
    let mut reg_lines = vec![
        read_line_timeout(&mut reader),
        read_line_timeout(&mut reader),
        read_line_timeout(&mut reader),
    ];
    reg_lines.sort();
    let mut expected_regs = vec![
        format!("REGISTER_PATH:{}", two_way_dir.display()),
        format!("REGISTER_PATH:{}", upload_only_dir.display()),
        format!("REGISTER_PATH:{}", download_mirror_dir.display()),
    ];
    expected_regs.sort();
    assert_eq!(reg_lines, expected_regs);

    // 2. Query root folders -> distinct mode badges
    writeln!(writer, "RETRIEVE_FOLDER_STATUS:{}", two_way_dir.display()).unwrap();
    writeln!(
        writer,
        "RETRIEVE_FOLDER_STATUS:{}",
        upload_only_dir.display()
    )
    .unwrap();
    writeln!(
        writer,
        "RETRIEVE_FOLDER_STATUS:{}",
        download_mirror_dir.display()
    )
    .unwrap();
    writer.flush().unwrap();
    assert_eq!(
        read_line_timeout(&mut reader),
        format!("STATUS:ROOT_TWO_WAY:{}", two_way_dir.display())
    );
    assert_eq!(
        read_line_timeout(&mut reader),
        format!("STATUS:ROOT_UPLOAD_ONLY:{}", upload_only_dir.display())
    );
    assert_eq!(
        read_line_timeout(&mut reader),
        format!(
            "STATUS:ROOT_DOWNLOAD_MIRROR:{}",
            download_mirror_dir.display()
        )
    );

    // 3. Query synced, ignored, and pending files inside TwoWay
    writeln!(writer, "RETRIEVE_FILE_STATUS:{}", synced_file.display()).unwrap();
    writeln!(writer, "RETRIEVE_FILE_STATUS:{}", ignored_file.display()).unwrap();
    writeln!(writer, "RETRIEVE_FILE_STATUS:{}", pending_file.display()).unwrap();
    writer.flush().unwrap();
    assert_eq!(
        read_line_timeout(&mut reader),
        format!("STATUS:OK:{}", synced_file.display())
    );
    assert_eq!(
        read_line_timeout(&mut reader),
        format!("STATUS:IGNORE:{}", ignored_file.display())
    );
    assert_eq!(
        read_line_timeout(&mut reader),
        format!("STATUS:PENDING:{}", pending_file.display())
    );

    // 4. Query child files inside UploadOnly & DownloadMirror
    writeln!(writer, "RETRIEVE_FILE_STATUS:{}", upload_synced.display()).unwrap();
    writeln!(writer, "RETRIEVE_FILE_STATUS:{}", upload_pending.display()).unwrap();
    writeln!(writer, "RETRIEVE_FILE_STATUS:{}", download_extra.display()).unwrap();
    writer.flush().unwrap();
    assert_eq!(
        read_line_timeout(&mut reader),
        format!("STATUS:OK:{}", upload_synced.display())
    );
    assert_eq!(
        read_line_timeout(&mut reader),
        format!("STATUS:PENDING:{}", upload_pending.display())
    );
    assert_eq!(
        read_line_timeout(&mut reader),
        format!("STATUS:PENDING:{}", download_extra.display())
    );

    // 5. Modify synced file locally -> immediately resolves to PENDING
    std::fs::write(&synced_file, b"hello world - modified locally!").unwrap();
    writeln!(writer, "RETRIEVE_FILE_STATUS:{}", synced_file.display()).unwrap();
    writer.flush().unwrap();
    assert_eq!(
        read_line_timeout(&mut reader),
        format!("STATUS:PENDING:{}", synced_file.display())
    );

    // 6. Live server push when file enters Syncing
    server.mark_path_syncing(1, "sub/hello.txt");
    assert_eq!(
        read_line_timeout(&mut reader),
        format!("STATUS:SYNC:{}", synced_file.display())
    );
    assert_eq!(
        read_line_timeout(&mut reader),
        format!("UPDATE_VIEW:{}", two_way_dir.join("sub").display())
    );

    // 7. Pause task pushes UPDATE_VIEW; root reports ROOT_TWO_WAY,PAUSED and child reports PAUSED
    two_way.status = TaskStatus::Paused;
    server.upsert_task(&two_way);
    assert_eq!(
        read_line_timeout(&mut reader),
        format!("UPDATE_VIEW:{}", two_way_dir.display())
    );
    writeln!(writer, "RETRIEVE_FOLDER_STATUS:{}", two_way_dir.display()).unwrap();
    writeln!(writer, "RETRIEVE_FILE_STATUS:{}", synced_file.display()).unwrap();
    writer.flush().unwrap();
    assert_eq!(
        read_line_timeout(&mut reader),
        format!("STATUS:ROOT_TWO_WAY,PAUSED:{}", two_way_dir.display())
    );
    assert_eq!(
        read_line_timeout(&mut reader),
        format!("STATUS:PAUSED:{}", synced_file.display())
    );

    // 8. Remove task pushes UNREGISTER_PATH + UPDATE_VIEW
    server.remove_task(1);
    assert_eq!(
        read_line_timeout(&mut reader),
        format!("UNREGISTER_PATH:{}", two_way_dir.display())
    );
    assert_eq!(
        read_line_timeout(&mut reader),
        format!("UPDATE_VIEW:{}", two_way_dir.display())
    );

    drop(writer);
    drop(reader);
    drop(server);
    assert!(!sock_path.exists(), "socket file should be cleaned up on Drop");
    let _ = std::fs::remove_dir_all(&tmp);
}
