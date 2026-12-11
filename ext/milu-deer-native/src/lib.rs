//! NSH native interface adapter and composition root for Milu Deer.
//!
//! Exports components, modules, and controllers to TSX (`milu-deer-native`).
//! Core business rules live in `crates/domain` and `crates/application`.

mod components;
mod controllers;
mod modules;

use nsh_core::prelude::*;

pub use components::{Badge, BadgeEvent, BadgeProps};
pub use controllers::{CounterController, SyncController};
pub use modules::Format;

/// Registers everything `App.tsx` and `src/` can import from `milu-deer-native`.
#[native_module("milu-deer-native")]
fn native(registry: &mut Registry) {
    registry
        .register::<Badge>()
        .module::<Format>()
        .class::<CounterController>()
        .class::<SyncController>();
}
