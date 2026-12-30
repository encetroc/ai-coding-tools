use rig_studio::{ipc, model, state, ui::StudioApp};
use std::env;
use std::path::PathBuf;
use std::process::ExitCode;

fn print_help() {
    println!(
        "\
rig-studio {} · multi-repo workspace for rig monorepos

Usage:
  rig-studio [PATH]

Options:
  -h, --help      Show this help message
  -V, --version   Show version information

Environment overrides (for isolated testing):
  RIG_STUDIO_SOCKET     Override per-user single-instance Unix socket path
  RIG_STUDIO_STATE_DIR  Override session/recent-repos state directory",
        env!("CARGO_PKG_VERSION")
    );
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let mut explicit_path: Option<PathBuf> = None;

    for arg in &args {
        match arg.as_str() {
            "-h" | "--help" => {
                print_help();
                return ExitCode::SUCCESS;
            }
            "-V" | "--version" => {
                println!("rig-studio {}", env!("CARGO_PKG_VERSION"));
                return ExitCode::SUCCESS;
            }
            other if other.starts_with('-') => {
                eprintln!("error: unknown option `{other}` (run `rig-studio --help` for usage)");
                return ExitCode::from(2);
            }
            path_arg => {
                if explicit_path.is_some() {
                    eprintln!("error: expected at most one PATH argument");
                    return ExitCode::from(2);
                }
                explicit_path = Some(PathBuf::from(path_arg));
            }
        }
    }

    // Resolve repo root from explicit PATH or current working directory
    let resolved_repo = if let Some(ref p) = explicit_path {
        if !p.exists() {
            eprintln!("error: path does not exist: {}", p.display());
            return ExitCode::from(1);
        }
        model::resolve_repo_root(p)
    } else {
        env::current_dir()
            .ok()
            .and_then(|cwd| model::resolve_repo_root(&cwd))
    };

    let socket_path = ipc::default_socket_path();
    let state_dir = state::default_state_dir();

    // Single-instance handoff: if another instance for this user is running,
    // forward the resolved repo path (or focus the existing window when launched
    // outside a repo) and exit cleanly.
    let handoff = if let Some(ref repo_root) = resolved_repo {
        ipc::try_send_open_repo(&socket_path, repo_root)
    } else {
        ipc::try_send_focus(&socket_path)
    };
    match handoff {
        Ok(true) => return ExitCode::SUCCESS,
        Ok(false) => {}
        Err(err) => {
            eprintln!(
                "rig-studio: warning: single-instance handoff failed ({err}); starting fresh instance"
            );
        }
    }

    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("Rig Studio")
            .with_app_id("rig.rig-studio")
            .with_decorations(false)
            .with_inner_size([1280.0, 720.0]),
        ..Default::default()
    };

    match eframe::run_native(
        "Rig Studio",
        options,
        Box::new(move |cc| {
            Ok(Box::new(StudioApp::new(
                cc,
                resolved_repo,
                socket_path,
                state_dir,
            )))
        }),
    ) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: failed to launch rig-studio: {err}");
            ExitCode::from(1)
        }
    }
}
