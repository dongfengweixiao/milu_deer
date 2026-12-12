//! Native desktop launcher for Milu Deer (`io.github.dongfengweixiao.milu_deer`).
//!
//! Launches the Rust + NSH desktop app, and implements `--screenshot <file.png>`
//! by rendering the real Windows NSH window in the background without stealing
//! focus, capturing a PNG screenshot, and exiting cleanly.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::time::{SystemTime, UNIX_EPOCH};

fn find_nsh_binary() -> PathBuf {
    let exe_name = if cfg!(windows) { "nsh.exe" } else { "nsh" };
    if let Ok(path_var) = env::var("PATH") {
        for dir in env::split_paths(&path_var) {
            let candidate = dir.join(exe_name);
            if candidate.is_file() {
                return candidate;
            }
        }
    }
    if cfg!(windows) {
        if let Ok(local_app_data) = env::var("LOCALAPPDATA") {
            let candidate = PathBuf::from(local_app_data).join("nsh").join("bin").join("nsh.exe");
            if candidate.is_file() {
                return candidate;
            }
        }
    } else if let Ok(home) = env::var("HOME") {
        let candidate = PathBuf::from(home).join(".local").join("bin").join("nsh");
        if candidate.is_file() {
            return candidate;
        }
    }
    PathBuf::from(exe_name)
}

fn resolve_project_dir() -> PathBuf {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let milu_child = manifest_dir.join("milu");
    if milu_child.join("nsh.json").is_file() {
        return milu_child;
    }
    for ancestor in manifest_dir.ancestors() {
        if ancestor.join("nsh.json").is_file() {
            return ancestor.to_path_buf();
        }
    }
    if let Ok(cwd) = env::current_dir() {
        if cwd.join("milu").join("nsh.json").is_file() {
            return cwd.join("milu");
        }
        if cwd.join("nsh.json").is_file() {
            return cwd;
        }
    }
    manifest_dir
}

fn resolve_abs_path(p: &str) -> PathBuf {
    let path = PathBuf::from(p);
    if path.is_absolute() {
        path
    } else {
        env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join(path)
    }
}

fn parse_screenshot_arg() -> Option<String> {
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--screenshot" {
            return args.next();
        }
        if let Some(rest) = arg.strip_prefix("--screenshot=") {
            return Some(rest.to_owned());
        }
    }
    None
}

fn run_screenshot(project_dir: &Path, out_arg: &str) -> ExitCode {
    let abs_out = resolve_abs_path(out_arg);
    if let Some(parent) = abs_out.parent() {
        let _ = fs::create_dir_all(parent);
    }

    let scripts_dir = project_dir.join("scripts");
    let _ = fs::create_dir_all(&scripts_dir);

    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp_test = scripts_dir.join(format!(".milu_deer_shot_{stamp}.test.tsx"));

    let escaped_out = abs_out
        .to_string_lossy()
        .replace('\\', "\\\\")
        .replace('"', "\\\"");
    let platform = if cfg!(windows) {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else {
        "linux"
    };

    let test_src = format!(
        "import {{ open, test }} from \"nsh/test\";\n\
         test(\"capture milu deer screenshot\", async () => {{\n\
           const app = await open(\"../App.tsx\", {{ platform: \"{platform}\", width: 960, height: 660 }});\n\
           await app.wait(900);\n\
           await app.screenshot(\"{escaped_out}\");\n\
         }});\n"
    );

    if let Err(err) = fs::write(&tmp_test, test_src) {
        eprintln!("milu-deer: failed to prepare screenshot script: {err}");
        return ExitCode::FAILURE;
    }

    let nsh = find_nsh_binary();
    let status = Command::new(&nsh)
        .current_dir(project_dir)
        .env("CARGO_HTTP_MULTIPLEXING", "false")
        .env("MILU_DEER_DISABLE_AUTO_SYNC", "1")
        .arg("test")
        .arg("--target")
        .arg(platform)
        .arg(&tmp_test)
        .status();

    let _ = fs::remove_file(&tmp_test);

    match status {
        Ok(s) if s.success() && abs_out.is_file() => ExitCode::SUCCESS,
        Ok(s) => {
            eprintln!("milu-deer: screenshot capture exited with status {s}");
            ExitCode::FAILURE
        }
        Err(err) => {
            eprintln!("milu-deer: failed to launch nsh at {}: {err}", nsh.display());
            ExitCode::FAILURE
        }
    }
}

fn main() -> ExitCode {
    let project_dir = resolve_project_dir();

    if let Some(out_path) = parse_screenshot_arg() {
        return run_screenshot(&project_dir, &out_path);
    }

    let nsh = find_nsh_binary();
    match Command::new(&nsh)
        .current_dir(&project_dir)
        .arg("run")
        .status()
    {
        Ok(s) if s.success() => ExitCode::SUCCESS,
        Ok(s) => {
            eprintln!("milu-deer: exited with status {s}");
            ExitCode::FAILURE
        }
        Err(err) => {
            eprintln!("milu-deer: failed to launch nsh at {}: {err}", nsh.display());
            ExitCode::FAILURE
        }
    }
}
