mod cleanup;
mod migrate;
mod scaffold;
mod skills;
mod update;

use anyhow::{Result, bail};
use serde_json::json;
use std::env;
use std::process::ExitCode;

fn print_help() {
    println!(
        "\
rig {} · toolchain utility CLI

Usage:
  rig doctor [--desktop|--gui|--wayland|--headless] [--preview] [--json]
  rig skills -g [--replace] [--source DIR]
  rig skills -f PROJECT [--replace] [--source DIR]
  rig new <repo_name>
  rig add app --desktop-egui <app_name> [--rig-bridge-path DIR]
  rig update [--source DIR]
  rig migrate [PROJECT_DIR] [--check] [--apply]
  rig cleanup [--dry-run] [--bin-dir DIR] [--state-dir DIR] [--source DIR]

Planned commands (not yet implemented):
  rig studio    Launch the rig-studio visibility app

Options:
  -h, --help      Show this help message
  -V, --version   Show version information",
        env!("CARGO_PKG_VERSION")
    );
}

fn validate_doctor_args(args: &[String]) -> Result<()> {
    let mut mode_count = 0usize;
    for arg in &args[1..] {
        match arg.as_str() {
            "--desktop" | "--gui" | "--wayland" | "--headless" => mode_count += 1,
            "--preview" | "--json" => {}
            other => bail!("unsupported option {other} for doctor"),
        }
    }
    if mode_count > 1 {
        bail!("conflicting display modes");
    }
    Ok(())
}

fn run_doctor(args: &[String]) -> ExitCode {
    if args.iter().skip(1).any(|a| a == "-h" || a == "--help") {
        println!(
            "rig doctor [--desktop|--gui|--wayland|--headless] [--preview] [--json]\n\
             Check host capabilities (CLI, Wayland/niri, headless labwc, Vulkan) and skill status."
        );
        return ExitCode::SUCCESS;
    }

    let as_json = args.iter().skip(1).any(|a| a == "--json");
    if let Err(err) = validate_doctor_args(args) {
        if as_json {
            println!("{}", json!({"error": format!("{err:#}")}));
        } else {
            eprintln!("error: {err:#}");
        }
        return ExitCode::from(2);
    }

    match rig_verify::doctor::doctor(args) {
        Ok(mut v) => {
            v["rig"] = json!(env!("CARGO_PKG_VERSION"));
            v["skills"] = skills::skills_status();
            let failed = v["status"] == "failed";
            if as_json {
                println!("{v}");
            } else {
                rig_verify::doctor::print_human(&v, "rig");
            }
            if failed {
                ExitCode::from(1)
            } else {
                ExitCode::SUCCESS
            }
        }
        Err(err) => {
            if as_json {
                println!("{}", json!({"error": format!("{err:#}")}));
            } else {
                eprintln!("error: {err:#}");
            }
            ExitCode::from(2)
        }
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let Some(cmd) = args.first().map(String::as_str) else {
        print_help();
        return ExitCode::from(2);
    };

    match cmd {
        "-h" | "--help" | "help" => {
            print_help();
            ExitCode::SUCCESS
        }
        "-V" | "--version" => {
            println!("rig {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        "doctor" => run_doctor(&args),
        "skills" => match skills::run_skills(&args[1..]) {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("error: {err:#}");
                ExitCode::from(1)
            }
        },
        "new" => match scaffold::run_new(&args[1..]) {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("error: {err:#}");
                ExitCode::from(1)
            }
        },
        "add" => match scaffold::run_add(&args[1..]) {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("error: {err:#}");
                ExitCode::from(1)
            }
        },
        "update" => match update::run_update(&args[1..]) {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("error: {err:#}");
                ExitCode::from(1)
            }
        },
        "migrate" => match migrate::run_migrate(&args[1..]) {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("error: {err:#}");
                ExitCode::from(1)
            }
        },
        "cleanup" => match cleanup::run_cleanup(&args[1..]) {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("error: {err:#}");
                ExitCode::from(1)
            }
        },
        "studio" => {
            eprintln!(
                "rig {cmd}: not yet implemented. See .scratch/ai-coding-tools/roadmap.md for planned milestones."
            );
            ExitCode::from(2)
        }
        other => {
            eprintln!("error: unknown command `{other}` (run `rig --help` for usage)");
            ExitCode::from(2)
        }
    }
}
