//! hyprlock — SigmaOS lock-screen config tool.
//!
//! Usage:
//!   hyprlock parse|list|render|check [file]
//!
//! Default file: $XDG_CONFIG_HOME/hypr/hyprlock.conf or
//! ~/.config/hypr/hyprlock.conf.

use sigmaos_hyprlock::lockcfg::{self, HyprlockConfig};
use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;

fn default_path() -> PathBuf {
    if let Ok(x) = std::env::var("XDG_CONFIG_HOME") {
        return PathBuf::from(x).join("hypr/hyprlock.conf");
    }
    if let Ok(h) = std::env::var("HOME") {
        return PathBuf::from(h).join(".config/hypr/hyprlock.conf");
    }
    PathBuf::from("hyprlock.conf")
}

fn usage() -> ! {
    eprintln!("usage: hyprlock parse|list|render|check [file]");
    std::process::exit(2);
}

/// Write all output at once; a broken pipe (e.g. `| head`) exits quietly
/// instead of panicking mid-print.
fn emit(text: &str) -> ExitCode {
    let mut out = std::io::stdout().lock();
    match out.write_all(text.as_bytes()).and_then(|_| out.flush()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) if e.kind() == std::io::ErrorKind::BrokenPipe => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("hyprlock: write failed: {e}");
            ExitCode::FAILURE
        }
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(cmd) = args.first() else { usage() };
    let path = args.get(1).map(PathBuf::from).unwrap_or_else(default_path);

    let result = match cmd.as_str() {
        "parse" | "check" => HyprlockConfig::load(&path),
        "list" | "render" => std::fs::read_to_string(&path)
            .map_err(|e| lockcfg::LockError::BadLine(0, format!("{}: {e}", path.display())))
            .and_then(|t| lockcfg::parse(&t)),
        _ => usage(),
    };

    match (cmd.as_str(), result) {
        (_, Err(e)) => {
            eprintln!("hyprlock: {e}");
            ExitCode::FAILURE
        }
        ("parse" | "check", Ok(cfg)) => emit(&format!("ok: {} block(s)\n", cfg.len())),
        ("list", Ok(cfg)) => {
            let mut s = String::new();
            for b in &cfg.blocks {
                s.push_str(&format!("{} {{}} ({} keys)\n", b.name, b.len()));
                for (k, v) in &b.pairs {
                    s.push_str(&format!("    {k} = {v}\n"));
                }
            }
            emit(&s)
        }
        ("render", Ok(cfg)) => emit(&cfg.render()),
        _ => unreachable!(),
    }
}
