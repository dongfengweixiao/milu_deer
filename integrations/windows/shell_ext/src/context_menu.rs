//! Windows 11 top-level File Explorer context menu (`IExplorerCommand` + `IEnumExplorerCommand`)
//! exposing Milu Deer sync actions ("立即同步", "下载到本地", "始终保留在此设备上",
//! "取消始终保留", "释放空间") inside registered sync roots.

#![cfg(windows)]

use crate::pipe_client::{dispatch_action_async, is_path_in_sync_root, query_is_cloud_path};
use crate::protocol::MiluSubCommandKind;
use crate::{CLSID_CONTEXT_MENU, resolve_icon_resource};
use std::sync::atomic::{AtomicUsize, Ordering};
use windows::Win32::Foundation::{E_NOTIMPL, E_POINTER, S_FALSE, S_OK};
use windows::Win32::System::Com::{CoTaskMemAlloc, IBindCtx};
use windows::Win32::UI::Shell::{
    ECF_DEFAULT, ECF_HASSUBCOMMANDS, ECS_DISABLED, ECS_ENABLED, ECS_HIDDEN, IEnumExplorerCommand,
    IEnumExplorerCommand_Impl, IExplorerCommand, IExplorerCommand_Impl, IShellItemArray,
    SIGDN_FILESYSPATH,
};
use windows_core::{BOOL, Error, GUID, HRESULT, PWSTR, Ref, Result, implement};

/// Allocates a null-terminated UTF-16 string via `CoTaskMemAlloc` as required by `IExplorerCommand`.
fn alloc_co_task_pwstr(text: &str) -> Result<PWSTR> {
    let utf16: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let byte_len = utf16.len() * std::mem::size_of::<u16>();
    let ptr = unsafe { CoTaskMemAlloc(byte_len) as *mut u16 };
    if ptr.is_null() {
        return Err(Error::from(E_POINTER));
    }
    unsafe {
        std::ptr::copy_nonoverlapping(utf16.as_ptr(), ptr, utf16.len());
    }
    Ok(PWSTR(ptr))
}

/// Extracts filesystem paths from the Explorer selection (`IShellItemArray`).
fn extract_selection_paths(items: &Ref<IShellItemArray>) -> Vec<String> {
    let Ok(array) = items.ok() else {
        return Vec::new();
    };
    let count = unsafe { array.GetCount().unwrap_or(0) };
    let mut paths = Vec::with_capacity(count as usize);
    for idx in 0..count {
        let Ok(item) = (unsafe { array.GetItemAt(idx) }) else {
            continue;
        };
        let Ok(pwstr) = (unsafe { item.GetDisplayName(SIGDN_FILESYSPATH) }) else {
            continue;
        };
        if !pwstr.is_null() {
            if let Ok(s) = unsafe { pwstr.to_string() } {
                if !s.is_empty() {
                    paths.push(s);
                }
            }
            unsafe {
                windows::Win32::System::Com::CoTaskMemFree(Some(
                    pwstr.0 as *const core::ffi::c_void,
                ));
            }
        }
    }
    paths
}

fn canonical_guid_for_sub_command(kind: MiluSubCommandKind) -> GUID {
    let tail = match kind {
        MiluSubCommandKind::SyncNow => 0x11,
        MiluSubCommandKind::Hydrate => 0x12,
        MiluSubCommandKind::Pin => 0x13,
        MiluSubCommandKind::Unpin => 0x14,
        MiluSubCommandKind::Dehydrate => 0x15,
    };
    GUID::from_values(
        0xb4e1_c2a0,
        0x7f3d,
        0x4b58,
        [0x9a, 0x12, 0x1d, 0x6e, 0xf5, 0x00, 0x00, tail],
    )
}

/// Top-level cascading "麋鹿同步 (Milu Deer)" command registered via `desktop4:FileExplorerContextMenus`.
#[implement(IExplorerCommand)]
pub struct MiluRootExplorerCommand;

impl MiluRootExplorerCommand {
    pub fn new() -> Self {
        Self
    }
}

impl Default for MiluRootExplorerCommand {
    fn default() -> Self {
        Self::new()
    }
}

impl IExplorerCommand_Impl for MiluRootExplorerCommand_Impl {
    fn GetTitle(&self, _psiitemarray: Ref<IShellItemArray>) -> Result<PWSTR> {
        alloc_co_task_pwstr("麋鹿同步 (Milu Deer)")
    }

    fn GetIcon(&self, _psiitemarray: Ref<IShellItemArray>) -> Result<PWSTR> {
        alloc_co_task_pwstr(&resolve_icon_resource("milu-deer-app.ico"))
    }

    fn GetToolTip(&self, _psiitemarray: Ref<IShellItemArray>) -> Result<PWSTR> {
        alloc_co_task_pwstr("管理 Milu Deer 飞牛 NAS 同步与按需云端文件")
    }

    fn GetCanonicalName(&self) -> Result<GUID> {
        Ok(CLSID_CONTEXT_MENU)
    }

    fn GetState(&self, psiitemarray: Ref<IShellItemArray>, _foktobeslow: BOOL) -> Result<u32> {
        let paths = extract_selection_paths(&psiitemarray);
        let in_root = paths.iter().any(|p| is_path_in_sync_root(p));
        if in_root {
            Ok(ECS_ENABLED.0 as u32)
        } else {
            Ok(ECS_HIDDEN.0 as u32)
        }
    }

    fn Invoke(&self, _psiitemarray: Ref<IShellItemArray>, _pbc: Ref<IBindCtx>) -> Result<()> {
        Ok(())
    }

    fn GetFlags(&self) -> Result<u32> {
        Ok(ECF_HASSUBCOMMANDS.0 as u32)
    }

    fn EnumSubCommands(&self) -> Result<IEnumExplorerCommand> {
        Ok(MiluSubCommandEnum::new().into())
    }
}

/// Leaf command inside the "麋鹿同步 (Milu Deer)" submenu.
#[implement(IExplorerCommand)]
struct MiluLeafExplorerCommand {
    kind: MiluSubCommandKind,
}

impl IExplorerCommand_Impl for MiluLeafExplorerCommand_Impl {
    fn GetTitle(&self, _psiitemarray: Ref<IShellItemArray>) -> Result<PWSTR> {
        alloc_co_task_pwstr(self.kind.title())
    }

    fn GetIcon(&self, _psiitemarray: Ref<IShellItemArray>) -> Result<PWSTR> {
        alloc_co_task_pwstr(&resolve_icon_resource(self.kind.icon_file()))
    }

    fn GetToolTip(&self, _psiitemarray: Ref<IShellItemArray>) -> Result<PWSTR> {
        alloc_co_task_pwstr(self.kind.tooltip())
    }

    fn GetCanonicalName(&self) -> Result<GUID> {
        Ok(canonical_guid_for_sub_command(self.kind))
    }

    fn GetState(&self, psiitemarray: Ref<IShellItemArray>, foktobeslow: BOOL) -> Result<u32> {
        let paths = extract_selection_paths(&psiitemarray);
        let Some(first) = paths.first() else {
            return Ok(ECS_HIDDEN.0 as u32);
        };
        let in_root = is_path_in_sync_root(first);
        if !in_root {
            return Ok(ECS_HIDDEN.0 as u32);
        }
        if !self.kind.requires_on_demand_cloud() {
            return Ok(ECS_ENABLED.0 as u32);
        }
        if !foktobeslow.as_bool() {
            // Let Explorer query asynchronously on a worker thread if needed, or show enabled
            // when cached root is known.
            return Ok(ECS_ENABLED.0 as u32);
        }
        let is_cloud = query_is_cloud_path(first);
        if self.kind.is_visible(in_root, is_cloud) {
            Ok(ECS_ENABLED.0 as u32)
        } else {
            Ok(ECS_DISABLED.0 as u32)
        }
    }

    fn Invoke(&self, psiitemarray: Ref<IShellItemArray>, _pbc: Ref<IBindCtx>) -> Result<()> {
        let paths = extract_selection_paths(&psiitemarray);
        for path in paths {
            let cmd = self.kind.format_command(&path);
            dispatch_action_async(cmd);
        }
        Ok(())
    }

    fn GetFlags(&self) -> Result<u32> {
        Ok(ECF_DEFAULT.0 as u32)
    }

    fn EnumSubCommands(&self) -> Result<IEnumExplorerCommand> {
        Err(Error::from(E_NOTIMPL))
    }
}

/// Enumerator yielding all 5 Milu Deer submenu items to Explorer.
#[implement(IEnumExplorerCommand)]
struct MiluSubCommandEnum {
    index: AtomicUsize,
}

impl MiluSubCommandEnum {
    fn new() -> Self {
        Self {
            index: AtomicUsize::new(0),
        }
    }
}

impl IEnumExplorerCommand_Impl for MiluSubCommandEnum_Impl {
    fn Next(
        &self,
        celt: u32,
        puicommand: *mut Option<IExplorerCommand>,
        pceltfetched: *mut u32,
    ) -> HRESULT {
        if puicommand.is_null() {
            return E_POINTER;
        }
        let mut fetched: u32 = 0;
        while fetched < celt {
            let current = self.index.load(Ordering::Acquire);
            if current >= MiluSubCommandKind::ALL.len() {
                break;
            }
            if self
                .index
                .compare_exchange(current, current + 1, Ordering::AcqRel, Ordering::Acquire)
                .is_err()
            {
                continue;
            }
            let kind = MiluSubCommandKind::ALL[current];
            let cmd: IExplorerCommand = MiluLeafExplorerCommand { kind }.into();
            unsafe {
                puicommand.add(fetched as usize).write(Some(cmd));
            }
            fetched += 1;
        }
        if !pceltfetched.is_null() {
            unsafe {
                *pceltfetched = fetched;
            }
        }
        if fetched == celt { S_OK } else { S_FALSE }
    }

    fn Skip(&self, celt: u32) -> Result<()> {
        loop {
            let cur = self.index.load(Ordering::Acquire);
            let next = (cur + celt as usize).min(MiluSubCommandKind::ALL.len());
            if self
                .index
                .compare_exchange(cur, next, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
            {
                break;
            }
        }
        Ok(())
    }

    fn Reset(&self) -> Result<()> {
        self.index.store(0, Ordering::Release);
        Ok(())
    }

    fn Clone(&self) -> Result<IEnumExplorerCommand> {
        Ok(MiluSubCommandEnum {
            index: AtomicUsize::new(self.index.load(Ordering::Acquire)),
        }
        .into())
    }
}
