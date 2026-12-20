//! WinRT `IStorageProviderItemPropertySource` COM handler exposing Milu Deer extended sync
//! states (`Conflict`, `Paused`, `Ignored`, `Error`, `Pending`, `Syncing`) in Windows File
//! Explorer's native "Status" column.

#![cfg(windows)]

use crate::pipe_client::query_custom_state;
use crate::protocol::custom_state_descriptor;
use crate::resolve_icon_resource;
use windows::Storage::Provider::{
    IStorageProviderItemPropertySource, IStorageProviderItemPropertySource_Impl,
    StorageProviderItemProperty,
};
use windows_collections::IIterable;
use windows_core::{HSTRING, Result, implement};

/// COM/WinRT class registered under `desktop3:CloudFiles` -> `CloudFilesCustomStates` in
/// `AppxManifest.xml` (`CLSID = {B4E1C2A0-7F3D-4B58-9A12-1D6EF5000001}`).
#[implement(IStorageProviderItemPropertySource)]
pub struct MiluCustomStateProvider;

impl MiluCustomStateProvider {
    pub fn new() -> Self {
        Self
    }
}

impl Default for MiluCustomStateProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl IStorageProviderItemPropertySource_Impl for MiluCustomStateProvider_Impl {
    fn GetItemProperties(
        &self,
        item_path: &HSTRING,
    ) -> Result<IIterable<StorageProviderItemProperty>> {
        let mut props: Vec<Option<StorageProviderItemProperty>> = Vec::new();
        let path_str = item_path.to_string_lossy();

        if let Some(resp) = query_custom_state(&path_str) {
            if let Some(desc) = custom_state_descriptor(resp.custom_state_id) {
                if let Ok(prop) = StorageProviderItemProperty::new() {
                    let _ = prop.SetId(desc.id);
                    let _ = prop.SetValue(&HSTRING::from(desc.label));
                    let icon_res = resolve_icon_resource(desc.icon_file);
                    let _ = prop.SetIconResource(&HSTRING::from(icon_res));
                    props.push(Some(prop));
                }
            }
        }

        Ok(IIterable::from(props))
    }
}
