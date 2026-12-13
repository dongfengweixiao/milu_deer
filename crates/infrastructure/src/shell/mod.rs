pub mod dolphin_status_server;

pub use dolphin_status_server::{
    DolphinStatusServer, STATUS_PROTOCOL_VERSION, default_dolphin_status_socket_path,
};

/// Neutral alias for the shared Linux file manager status IPC server (Dolphin / Nautilus).
pub type LinuxFileStatusServer = DolphinStatusServer;
