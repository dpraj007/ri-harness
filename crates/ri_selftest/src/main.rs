//! Runs the checks of every Ri crate.
//!
//!   ri_selftest list            prints one `crate::check` name per line
//!   ri_selftest <crate::check>  runs that check; exit 0 on pass, 1 on failure, 2 if unknown
//!   ri_selftest all             runs everything in this process and prints a summary
//!
//! A panic under Rattle kills the process with SIGILL, so CI runs one check per process: a crash then
//! costs one check and names it.

use std::io::Write;

fn crate_names(krate: &str) -> &'static [&'static str] {
    match krate {
        "ri_json" => ri_json::checks::NAMES,
        "ri_text" => ri_text::checks::NAMES,
        "ri_edit" => ri_edit::checks::NAMES,
        "ri_wire" => ri_wire::checks::NAMES,
        "ri_os" => ri_os::checks::NAMES,
        "ri_agent" => ri_agent::checks::NAMES,
        "ri_tools" => ri_tools::checks::NAMES,
        "ri_cli" => ri_cli::checks::NAMES,
        _ => &[],
    }
}

fn run_in_crate(krate: &str, name: &str) -> Option<Result<(), String>> {
    match krate {
        "ri_json" => ri_json::checks::run(name),
        "ri_text" => ri_text::checks::run(name),
        "ri_edit" => ri_edit::checks::run(name),
        "ri_wire" => ri_wire::checks::run(name),
        "ri_os" => ri_os::checks::run(name),
        "ri_agent" => ri_agent::checks::run(name),
        "ri_tools" => ri_tools::checks::run(name),
        "ri_cli" => ri_cli::checks::run(name),
        _ => None,
    }
}

const CRATES: &[&str] = &["ri_json", "ri_text", "ri_edit", "ri_wire", "ri_os", "ri_agent", "ri_tools", "ri_cli"];

fn all_names() -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for krate in CRATES {
        for name in crate_names(krate) {
            names.push(format!("{krate}::{name}"));
        }
    }
    names
}

fn run_full_name(full: &str) -> Option<Result<(), String>> {
    let (krate, name) = full.split_once("::")?;
    run_in_crate(krate, name)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let command: &str = if args.len() > 1 { args[1].as_str() } else { "all" };
    let mut out = std::io::stdout();

    if command == "list" {
        for name in all_names() {
            let _ = writeln!(out, "{name}");
        }
        let _ = out.flush();
        std::process::exit(0);
    }

    if command == "all" {
        let names = all_names();
        let mut failed: usize = 0;
        for name in &names {
            match run_full_name(name.as_str()) {
                Some(Ok(())) => {
                    let _ = writeln!(out, "ok    {name}");
                }
                Some(Err(message)) => {
                    failed += 1;
                    let _ = writeln!(out, "FAIL  {name}: {message}");
                }
                None => {
                    failed += 1;
                    let _ = writeln!(out, "FAIL  {name}: listed but not handled");
                }
            }
            let _ = out.flush();
        }
        let _ = writeln!(out, "{} checks, {} failed", names.len(), failed);
        let _ = out.flush();
        std::process::exit(if failed == 0 { 0 } else { 1 });
    }

    match run_full_name(command) {
        Some(Ok(())) => {
            let _ = writeln!(out, "ok    {command}");
            let _ = out.flush();
            std::process::exit(0);
        }
        Some(Err(message)) => {
            let _ = writeln!(out, "FAIL  {command}: {message}");
            let _ = out.flush();
            std::process::exit(1);
        }
        None => {
            let _ = writeln!(out, "unknown check: {command}");
            let _ = out.flush();
            std::process::exit(2);
        }
    }
}
