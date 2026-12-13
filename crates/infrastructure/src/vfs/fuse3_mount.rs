//! Safe Rust lifecycle wrapper around the `libfuse3` C bridge (`fuse3_bridge.c`).

use crate::vfs::cloud_tree::CloudVfsState;
use std::path::Path;
use std::sync::Arc;

#[cfg(milu_has_fuse3)]
use std::ffi::{CStr, CString, c_char, c_int, c_void};
#[cfg(milu_has_fuse3)]
use std::path::PathBuf;
#[cfg(milu_has_fuse3)]
use std::process::Command;
#[cfg(milu_has_fuse3)]
use std::thread::JoinHandle;

/// Returns true if this binary was compiled with Linux `libfuse3` support.
pub fn is_fuse3_compiled() -> bool {
    cfg!(milu_has_fuse3)
}

/// Best-effort lazy unmount of a stale or active FUSE3 mountpoint via `fusermount3 -uz`.
pub fn force_unmount_mountpoint(mount_point: &Path) {
    #[cfg(target_os = "linux")]
    {
        let _ = std::process::Command::new("fusermount3")
            .arg("-uz")
            .arg(mount_point)
            .status();
    }
    #[cfg(not(target_os = "linux"))]
    let _ = mount_point;
}

/// Checks `/proc/self/mountinfo` to determine if `mount_point` is currently a FUSE mount.
pub fn is_fuse_mounted(mount_point: &Path) -> bool {
    #[cfg(target_os = "linux")]
    {
        let target = mount_point.to_string_lossy();
        let target_clean = target.trim_end_matches('/');
        if let Ok(content) = std::fs::read_to_string("/proc/self/mountinfo") {
            return content.lines().any(|line| {
                let parts: Vec<&str> = line.split(' ').collect();
                parts.get(4).is_some_and(|mp| mp.trim_end_matches('/') == target_clean)
                    && line.contains("fuse")
            });
        }
        false
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = mount_point;
        false
    }
}

#[cfg(milu_has_fuse3)]
mod ffi {
    use super::*;

    #[repr(C)]
    pub struct MiluFuseAttr {
        pub is_dir: c_int,
        pub mode: u32,
        pub size: u64,
        pub blocks: u64,
        pub mtime: i64,
        pub nlink: u32,
        pub uid: u32,
        pub gid: u32,
    }

    pub type MiluDirEmitFn =
        unsafe extern "C" fn(ctx: *mut c_void, name: *const c_char, is_dir: c_int) -> c_int;

    #[repr(C)]
    pub struct MiluFuseCallbacks {
        pub getattr: unsafe extern "C" fn(*mut c_void, *const c_char, *mut MiluFuseAttr) -> c_int,
        pub readdir:
            unsafe extern "C" fn(*mut c_void, *const c_char, *mut c_void, MiluDirEmitFn) -> c_int,
        pub open:
            unsafe extern "C" fn(*mut c_void, *const c_char, c_int, u32, *mut u64) -> c_int,
        pub create: unsafe extern "C" fn(*mut c_void, *const c_char, c_int, *mut u64) -> c_int,
        pub read: unsafe extern "C" fn(*mut c_void, u64, *mut c_char, usize, i64) -> c_int,
        pub write: unsafe extern "C" fn(*mut c_void, u64, *const c_char, usize, i64) -> c_int,
        pub truncate:
            unsafe extern "C" fn(*mut c_void, *const c_char, i64, c_int, u64, u32) -> c_int,
        pub flush: unsafe extern "C" fn(*mut c_void, u64) -> c_int,
        pub release: unsafe extern "C" fn(*mut c_void, u64) -> c_int,
        pub mkdir: unsafe extern "C" fn(*mut c_void, *const c_char) -> c_int,
        pub unlink: unsafe extern "C" fn(*mut c_void, *const c_char) -> c_int,
        pub rmdir: unsafe extern "C" fn(*mut c_void, *const c_char) -> c_int,
        pub rename:
            unsafe extern "C" fn(*mut c_void, *const c_char, *const c_char, u32) -> c_int,
        pub utimens: unsafe extern "C" fn(*mut c_void, *const c_char, i64) -> c_int,
        pub statfs_path: unsafe extern "C" fn(*mut c_void, *mut c_char, usize) -> c_int,
    }

    #[repr(C)]
    pub struct MiluFuseHandle {
        _private: [u8; 0],
    }

    unsafe extern "C" {
        pub fn milu_fuse3_create_and_mount(
            mount_point: *const c_char,
            fsname: *const c_char,
            userdata: *mut c_void,
            cb: *const MiluFuseCallbacks,
        ) -> *mut MiluFuseHandle;
        pub fn milu_fuse3_run_loop(h: *mut MiluFuseHandle) -> c_int;
        pub fn milu_fuse3_signal_exit(h: *mut MiluFuseHandle);
        pub fn milu_fuse3_unmount_and_destroy(h: *mut MiluFuseHandle);
    }

    struct RawHandlePtr(*mut MiluFuseHandle);
    unsafe impl Send for RawHandlePtr {}
    unsafe impl Sync for RawHandlePtr {}

    unsafe fn state_ref<'a>(userdata: *mut c_void) -> &'a CloudVfsState {
        unsafe { &*(userdata as *const CloudVfsState) }
    }

    unsafe fn cstr_to_str<'a>(ptr: *const c_char) -> &'a str {
        if ptr.is_null() {
            ""
        } else {
            unsafe { CStr::from_ptr(ptr) }.to_str().unwrap_or("")
        }
    }

    unsafe extern "C" fn cb_getattr(
        userdata: *mut c_void,
        path: *const c_char,
        out_attr: *mut MiluFuseAttr,
    ) -> c_int {
        let state = unsafe { state_ref(userdata) };
        let path_str = unsafe { cstr_to_str(path) };
        match state.getattr(path_str) {
            Ok(a) => {
                unsafe {
                    (*out_attr).is_dir = i32::from(a.is_dir);
                    (*out_attr).mode = a.mode;
                    (*out_attr).size = a.size;
                    (*out_attr).blocks = a.blocks;
                    (*out_attr).mtime = a.mtime;
                    (*out_attr).nlink = a.nlink;
                    (*out_attr).uid = a.uid;
                    (*out_attr).gid = a.gid;
                }
                0
            }
            Err(errno) => -errno,
        }
    }

    unsafe extern "C" fn cb_readdir(
        userdata: *mut c_void,
        path: *const c_char,
        emit_ctx: *mut c_void,
        emit: MiluDirEmitFn,
    ) -> c_int {
        let state = unsafe { state_ref(userdata) };
        let path_str = unsafe { cstr_to_str(path) };
        match state.readdir(path_str) {
            Ok(entries) => {
                for entry in entries {
                    if let Ok(cname) = CString::new(entry.name) {
                        let rc = unsafe { emit(emit_ctx, cname.as_ptr(), i32::from(entry.is_dir)) };
                        if rc != 0 {
                            break;
                        }
                    }
                }
                0
            }
            Err(errno) => -errno,
        }
    }

    unsafe extern "C" fn cb_open(
        userdata: *mut c_void,
        path: *const c_char,
        flags: c_int,
        pid: u32,
        out_fh: *mut u64,
    ) -> c_int {
        let state = unsafe { state_ref(userdata) };
        let path_str = unsafe { cstr_to_str(path) };
        match state.open(path_str, flags, pid) {
            Ok(fh) => {
                unsafe { *out_fh = fh };
                0
            }
            Err(errno) => -errno,
        }
    }

    unsafe extern "C" fn cb_create(
        userdata: *mut c_void,
        path: *const c_char,
        flags: c_int,
        out_fh: *mut u64,
    ) -> c_int {
        let state = unsafe { state_ref(userdata) };
        let path_str = unsafe { cstr_to_str(path) };
        match state.create(path_str, flags) {
            Ok(fh) => {
                unsafe { *out_fh = fh };
                0
            }
            Err(errno) => -errno,
        }
    }

    unsafe extern "C" fn cb_read(
        userdata: *mut c_void,
        fh: u64,
        buf: *mut c_char,
        size: usize,
        offset: i64,
    ) -> c_int {
        if offset < 0 || buf.is_null() {
            return -libc::EINVAL;
        }
        let state = unsafe { state_ref(userdata) };
        let slice = unsafe { std::slice::from_raw_parts_mut(buf as *mut u8, size) };
        match state.read(fh, offset as u64, slice) {
            Ok(n) => n.min(c_int::MAX as usize) as c_int,
            Err(errno) => -errno,
        }
    }

    unsafe extern "C" fn cb_write(
        userdata: *mut c_void,
        fh: u64,
        buf: *const c_char,
        size: usize,
        offset: i64,
    ) -> c_int {
        if offset < 0 || buf.is_null() {
            return -libc::EINVAL;
        }
        let state = unsafe { state_ref(userdata) };
        let slice = unsafe { std::slice::from_raw_parts(buf as *const u8, size) };
        match state.write(fh, offset as u64, slice) {
            Ok(n) => n.min(c_int::MAX as usize) as c_int,
            Err(errno) => -errno,
        }
    }

    unsafe extern "C" fn cb_truncate(
        userdata: *mut c_void,
        path: *const c_char,
        size: i64,
        has_fh: c_int,
        fh: u64,
        pid: u32,
    ) -> c_int {
        if size < 0 {
            return -libc::EINVAL;
        }
        let state = unsafe { state_ref(userdata) };
        let path_str = unsafe { cstr_to_str(path) };
        let fh_opt = if has_fh != 0 { Some(fh) } else { None };
        match state.truncate(path_str, size as u64, fh_opt, pid) {
            Ok(()) => 0,
            Err(errno) => -errno,
        }
    }

    unsafe extern "C" fn cb_flush(userdata: *mut c_void, fh: u64) -> c_int {
        let state = unsafe { state_ref(userdata) };
        match state.flush(fh) {
            Ok(()) => 0,
            Err(errno) => -errno,
        }
    }

    unsafe extern "C" fn cb_release(userdata: *mut c_void, fh: u64) -> c_int {
        let state = unsafe { state_ref(userdata) };
        match state.release(fh) {
            Ok(()) => 0,
            Err(errno) => -errno,
        }
    }

    unsafe extern "C" fn cb_mkdir(userdata: *mut c_void, path: *const c_char) -> c_int {
        let state = unsafe { state_ref(userdata) };
        let path_str = unsafe { cstr_to_str(path) };
        match state.mkdir(path_str) {
            Ok(()) => 0,
            Err(errno) => -errno,
        }
    }

    unsafe extern "C" fn cb_unlink(userdata: *mut c_void, path: *const c_char) -> c_int {
        let state = unsafe { state_ref(userdata) };
        let path_str = unsafe { cstr_to_str(path) };
        match state.unlink(path_str) {
            Ok(()) => 0,
            Err(errno) => -errno,
        }
    }

    unsafe extern "C" fn cb_rmdir(userdata: *mut c_void, path: *const c_char) -> c_int {
        let state = unsafe { state_ref(userdata) };
        let path_str = unsafe { cstr_to_str(path) };
        match state.rmdir(path_str) {
            Ok(()) => 0,
            Err(errno) => -errno,
        }
    }

    unsafe extern "C" fn cb_rename(
        userdata: *mut c_void,
        oldpath: *const c_char,
        newpath: *const c_char,
        pid: u32,
    ) -> c_int {
        let state = unsafe { state_ref(userdata) };
        let old_str = unsafe { cstr_to_str(oldpath) };
        let new_str = unsafe { cstr_to_str(newpath) };
        match state.rename(old_str, new_str, pid) {
            Ok(()) => 0,
            Err(errno) => -errno,
        }
    }

    unsafe extern "C" fn cb_utimens(
        userdata: *mut c_void,
        path: *const c_char,
        mtime_secs: i64,
    ) -> c_int {
        let state = unsafe { state_ref(userdata) };
        let path_str = unsafe { cstr_to_str(path) };
        match state.utimens(path_str, mtime_secs) {
            Ok(()) => 0,
            Err(errno) => -errno,
        }
    }

    unsafe extern "C" fn cb_statfs_path(
        userdata: *mut c_void,
        buf: *mut c_char,
        buf_len: usize,
    ) -> c_int {
        if buf.is_null() || buf_len == 0 {
            return -libc::EINVAL;
        }
        let state = unsafe { state_ref(userdata) };
        let cache_str = state.cache_root().to_string_lossy();
        let bytes = cache_str.as_bytes();
        if bytes.len() + 1 > buf_len {
            return -libc::ENAMETOOLONG;
        }
        unsafe {
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), buf as *mut u8, bytes.len());
            *(buf.add(bytes.len())) = 0;
        }
        0
    }

    /// Running Linux FUSE3 mount session with automatic clean unmount on `Drop`.
    pub struct Fuse3MountSession {
        mount_point: PathBuf,
        handle: RawHandlePtr,
        loop_thread: Option<JoinHandle<()>>,
        /// Keeps `CloudVfsState` alive for the exact lifetime of the FUSE session.
        _state: Arc<CloudVfsState>,
    }

    impl Fuse3MountSession {
        pub fn mount(state: Arc<CloudVfsState>) -> Result<Self, String> {
            let mount_point = state.mount_point().to_path_buf();
            if is_fuse_mounted(&mount_point) {
                force_unmount_mountpoint(&mount_point);
            }
            std::fs::create_dir_all(&mount_point)
                .map_err(|e| format!("创建 FUSE3 挂载目录失败 {}: {e}", mount_point.display()))?;
            std::fs::create_dir_all(state.cache_root())
                .map_err(|e| format!("创建按需同步缓存目录失败 {}: {e}", state.cache_root().display()))?;

            let c_mount = CString::new(mount_point.to_string_lossy().as_bytes())
                .map_err(|_| "挂载路径包含非法空字符".to_owned())?;
            let c_fsname = CString::new(format!("milu-deer-{}", state.task_id()))
                .map_err(|_| "fsname 无效".to_owned())?;

            let callbacks = MiluFuseCallbacks {
                getattr: cb_getattr,
                readdir: cb_readdir,
                open: cb_open,
                create: cb_create,
                read: cb_read,
                write: cb_write,
                truncate: cb_truncate,
                flush: cb_flush,
                release: cb_release,
                mkdir: cb_mkdir,
                unlink: cb_unlink,
                rmdir: cb_rmdir,
                rename: cb_rename,
                utimens: cb_utimens,
                statfs_path: cb_statfs_path,
            };

            let userdata = Arc::as_ptr(&state) as *mut c_void;
            let raw_handle = unsafe {
                milu_fuse3_create_and_mount(
                    c_mount.as_ptr(),
                    c_fsname.as_ptr(),
                    userdata,
                    &callbacks,
                )
            };
            if raw_handle.is_null() {
                return Err(format!(
                    "挂载 FUSE3 失败（{}），请检查 /dev/fuse 与 fusermount3 权限",
                    mount_point.display()
                ));
            }

            let thread_handle = RawHandlePtr(raw_handle);
            let task_id = state.task_id();
            let loop_thread = std::thread::Builder::new()
                .name(format!("milu-fuse3-{task_id}"))
                .spawn(move || {
                    let h = thread_handle;
                    unsafe {
                        milu_fuse3_run_loop(h.0);
                    }
                })
                .map_err(|e| {
                    unsafe { milu_fuse3_unmount_and_destroy(raw_handle) };
                    format!("启动 FUSE3 事件循环线程失败: {e}")
                })?;

            tracing::info!(
                task_id,
                mount_point = %mount_point.display(),
                cache_root = %state.cache_root().display(),
                "Mounted Milu Deer FUSE3 on-demand sync filesystem"
            );

            Ok(Self {
                mount_point,
                handle: RawHandlePtr(raw_handle),
                loop_thread: Some(loop_thread),
                _state: state,
            })
        }
    }

    impl Drop for Fuse3MountSession {
        fn drop(&mut self) {
            unsafe {
                milu_fuse3_signal_exit(self.handle.0);
            }
            let _ = Command::new("fusermount3")
                .arg("-uz")
                .arg(&self.mount_point)
                .status();
            if let Some(t) = self.loop_thread.take() {
                let _ = t.join();
            }
            unsafe {
                milu_fuse3_unmount_and_destroy(self.handle.0);
            }
            tracing::info!(
                mount_point = %self.mount_point.display(),
                "Unmounted Milu Deer FUSE3 filesystem"
            );
        }
    }
}

#[cfg(milu_has_fuse3)]
pub use ffi::Fuse3MountSession;

#[cfg(not(milu_has_fuse3))]
pub struct Fuse3MountSession;

#[cfg(not(milu_has_fuse3))]
impl Fuse3MountSession {
    pub fn mount(_state: Arc<CloudVfsState>) -> Result<Self, String> {
        Err("当前构建未启用 libfuse3（仅 Linux 且安装了 fuse3 开发包时可用）".into())
    }
}
