//! Milu Deer Windows File Explorer Shell Extension (`milu_deer_shell_ext.dll`).
//!
//! Exposes two in-proc COM/WinRT classes declared in `integrations/windows/sparse_package/AppxManifest.xml`:
//! 1. `{B4E1C2A0-7F3D-4B58-9A12-1D6EF5000001}` — `IStorageProviderItemPropertySource`
//!    (renders Milu Deer custom sync states in Explorer's native "Status" column).
//! 2. `{B4E1C2A0-7F3D-4B58-9A12-1D6EF5000002}` — `IExplorerCommand`
//!    (renders Windows 11 top-level "麋鹿同步 (Milu Deer)" cascading context menu).

pub mod pipe_client;
pub mod protocol;

#[cfg(windows)]
pub mod context_menu;
#[cfg(windows)]
pub mod custom_state;

#[cfg(windows)]
use std::ffi::c_void;
#[cfg(windows)]
use std::path::PathBuf;
#[cfg(windows)]
use std::sync::atomic::{AtomicIsize, AtomicUsize, Ordering};
#[cfg(windows)]
use windows::Win32::Foundation::{
    CLASS_E_CLASSNOTAVAILABLE, CLASS_E_NOAGGREGATION, E_POINTER, HINSTANCE, S_FALSE, S_OK,
};
#[cfg(windows)]
use windows::Win32::System::Com::{IClassFactory, IClassFactory_Impl};
#[cfg(windows)]
use windows::Win32::System::LibraryLoader::GetModuleFileNameW;
#[cfg(windows)]
use windows_core::{BOOL, Error, GUID, HRESULT, IUnknown, Interface, Ref, Result, implement};

/// CLSID for `MiluCustomStateProvider` (`IStorageProviderItemPropertySource`).
#[cfg(windows)]
pub const CLSID_CUSTOM_STATE_PROVIDER: GUID = GUID::from_values(
    0xb4e1_c2a0,
    0x7f3d,
    0x4b58,
    [0x9a, 0x12, 0x1d, 0x6e, 0xf5, 0x00, 0x00, 0x01],
);

/// CLSID for `MiluRootExplorerCommand` (`IExplorerCommand`).
#[cfg(windows)]
pub const CLSID_CONTEXT_MENU: GUID = GUID::from_values(
    0xb4e1_c2a0,
    0x7f3d,
    0x4b58,
    [0x9a, 0x12, 0x1d, 0x6e, 0xf5, 0x00, 0x00, 0x02],
);

#[cfg(windows)]
static DLL_MODULE: AtomicIsize = AtomicIsize::new(0);
#[cfg(windows)]
static SERVER_LOCKS: AtomicUsize = AtomicUsize::new(0);

#[cfg(windows)]
const DLL_PROCESS_ATTACH: u32 = 1;

/// Resolves `<dll_directory>\icons\<icon_file>,0` for Explorer Status column & context menu icons.
#[cfg(windows)]
pub fn resolve_icon_resource(icon_file: &str) -> String {
    let raw_module = DLL_MODULE.load(Ordering::Acquire);
    if raw_module != 0 {
        let mut buf = [0u16; 520];
        let hmod = windows::Win32::Foundation::HMODULE(raw_module as *mut c_void);
        let len = unsafe { GetModuleFileNameW(Some(hmod), &mut buf) } as usize;
        if len > 0 && len < buf.len() {
            let dll_path = PathBuf::from(String::from_utf16_lossy(&buf[..len]));
            if let Some(dir) = dll_path.parent() {
                let candidate = dir.join("icons").join(icon_file);
                if candidate.is_file() {
                    return format!("{},0", candidate.display());
                }
            }
        }
    }
    "%SystemRoot%\\system32\\imageres.dll,-1043".to_owned()
}

#[cfg(windows)]
#[derive(Clone, Copy)]
enum FactoryTarget {
    CustomState,
    ContextMenu,
}

#[cfg(windows)]
#[implement(IClassFactory)]
struct MiluClassFactory {
    target: FactoryTarget,
}

#[cfg(windows)]
impl IClassFactory_Impl for MiluClassFactory_Impl {
    fn CreateInstance(
        &self,
        punkouter: Ref<IUnknown>,
        riid: *const GUID,
        ppvobject: *mut *mut c_void,
    ) -> Result<()> {
        if ppvobject.is_null() || riid.is_null() {
            return Err(Error::from(E_POINTER));
        }
        unsafe {
            *ppvobject = std::ptr::null_mut();
        }
        if !punkouter.is_null() {
            return Err(Error::from(CLASS_E_NOAGGREGATION));
        }
        let iid = unsafe { *riid };
        let hr = match self.target {
            FactoryTarget::CustomState => {
                let obj: IUnknown = custom_state::MiluCustomStateProvider::new().into();
                unsafe { obj.query(&iid, ppvobject) }
            }
            FactoryTarget::ContextMenu => {
                let obj: IUnknown = context_menu::MiluRootExplorerCommand::new().into();
                unsafe { obj.query(&iid, ppvobject) }
            }
        };
        hr.ok()
    }

    fn LockServer(&self, flock: BOOL) -> Result<()> {
        if flock.as_bool() {
            SERVER_LOCKS.fetch_add(1, Ordering::AcqRel);
        } else {
            loop {
                let n = SERVER_LOCKS.load(Ordering::Acquire);
                let next = n.saturating_sub(1);
                if SERVER_LOCKS
                    .compare_exchange(n, next, Ordering::AcqRel, Ordering::Acquire)
                    .is_ok()
                {
                    break;
                }
            }
        }
        Ok(())
    }
}

#[cfg(windows)]
#[unsafe(no_mangle)]
pub extern "system" fn DllMain(
    hinst_dll: HINSTANCE,
    fdw_reason: u32,
    _lpv_reserved: *mut c_void,
) -> BOOL {
    if fdw_reason == DLL_PROCESS_ATTACH {
        DLL_MODULE.store(hinst_dll.0 as isize, Ordering::Release);
    }
    BOOL(1)
}

#[cfg(windows)]
#[unsafe(no_mangle)]
pub unsafe extern "system" fn DllGetClassObject(
    rclsid: *const GUID,
    riid: *const GUID,
    ppv: *mut *mut c_void,
) -> HRESULT {
    if ppv.is_null() || rclsid.is_null() || riid.is_null() {
        return E_POINTER;
    }
    unsafe {
        *ppv = std::ptr::null_mut();
    }
    let clsid = unsafe { *rclsid };
    let target = if clsid == CLSID_CUSTOM_STATE_PROVIDER {
        FactoryTarget::CustomState
    } else if clsid == CLSID_CONTEXT_MENU {
        FactoryTarget::ContextMenu
    } else {
        return CLASS_E_CLASSNOTAVAILABLE;
    };
    let factory: IClassFactory = MiluClassFactory { target }.into();
    unsafe { factory.query(&*riid, ppv) }
}

#[cfg(windows)]
#[unsafe(no_mangle)]
pub extern "system" fn DllCanUnloadNow() -> HRESULT {
    if SERVER_LOCKS.load(Ordering::Acquire) == 0 {
        S_OK
    } else {
        S_FALSE
    }
}
