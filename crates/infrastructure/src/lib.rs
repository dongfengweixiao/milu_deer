//! Infrastructure layer: concrete implementations of domain port traits.

pub mod crypto;
pub mod fs;
pub mod logging;
pub mod network;
pub mod repositories;
pub mod shell;
pub mod vfs;

use milu_deer_domain::errors::DomainError;
use std::sync::Arc;
use tokio::runtime::{Builder as RuntimeBuilder, Runtime};

/// Builds a shared multi-threaded Tokio runtime for SQLite and network I/O adapters.
pub fn create_shared_io_runtime() -> Result<Arc<Runtime>, DomainError> {
    RuntimeBuilder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .thread_name("milu-io")
        .build()
        .map(Arc::new)
        .map_err(|e| DomainError::Storage(format!("创建共享异步运行时失败: {e}")))
}
