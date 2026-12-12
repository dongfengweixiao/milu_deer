//! Diagnostic runtime logging via `tracing` + `tracing-appender` (daily rolling files).

use crate::fs::AppPaths;
use std::fs;
use std::path::Path;
use std::sync::OnceLock;
use tracing_appender::non_blocking::WorkerGuard;
use tracing_subscriber::EnvFilter;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

static LOG_GUARD: OnceLock<WorkerGuard> = OnceLock::new();

/// Initializes daily rolling diagnostic logs under `<data_dir>/logs/milu-deer.log.YYYY-MM-DD`.
/// Safe to call multiple times; subsequent calls are no-ops.
pub fn init_default_logging() {
    let paths = AppPaths::resolve_default();
    init_logging_in_dir(&paths.logs_dir);
}

/// Initializes daily rolling diagnostic logs in `logs_dir`.
/// Safe to call multiple times; if another global subscriber is already active,
/// this returns cleanly without panicking.
pub fn init_logging_in_dir(logs_dir: &Path) {
    if LOG_GUARD.get().is_some() {
        return;
    }

    if let Err(err) = fs::create_dir_all(logs_dir) {
        eprintln!("milu-deer: failed to create logs directory {}: {err}", logs_dir.display());
        return;
    }

    let file_appender = tracing_appender::rolling::daily(logs_dir, "milu-deer.log");
    let (non_blocking, guard) = tracing_appender::non_blocking(file_appender);

    let env_filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("info,milu_deer=debug,sqlx=warn"));

    let file_layer = tracing_subscriber::fmt::layer()
        .with_writer(non_blocking)
        .with_ansi(false)
        .with_target(true)
        .with_thread_names(true);

    let stderr_layer = tracing_subscriber::fmt::layer()
        .with_writer(std::io::stderr)
        .with_target(true)
        .compact();

    let init_res = tracing_subscriber::registry()
        .with(env_filter)
        .with(file_layer)
        .with(stderr_layer)
        .try_init();

    if init_res.is_ok() {
        let _ = LOG_GUARD.set(guard);
        tracing::info!(
            logs_dir = %logs_dir.display(),
            "Initialized Milu Deer diagnostic tracing"
        );
    }
}
