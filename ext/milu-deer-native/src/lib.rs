//! NSH native interface adapter and composition root for Milu Deer.
//!
//! Exports native controllers to TSX (`milu-deer-native`).
//! Core business rules live in `crates/domain` and `crates/application`.

mod controllers;

use nsh_core::prelude::*;

pub use controllers::SyncController;

/// Registers everything `App.tsx` and `src/` can import from `milu-deer-native`.
#[native_module("milu-deer-native")]
fn native(registry: &mut Registry) {
    registry.class::<SyncController>();
}
