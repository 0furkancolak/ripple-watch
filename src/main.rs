mod changed_paths;
mod cli;
mod config_file;
mod debounce;
mod history;
mod ignore_rules;
mod keyboard;
mod label;
mod loop_guard;
mod notification;
mod outcome;
mod output;
mod placeholders;
mod process;
mod report;
mod rule;
mod runner;
mod session;
mod shared;
mod signal;
mod start_mark;
mod suggestion;
mod supervisor;
mod terminal;
mod walk;
mod watcher;

use std::error::Error;
use std::io::Write;
use std::path::Path;
use std::process::ExitCode;

use cli::{Request, Selected};
use rule::Plan;

const EXIT_FAILURE: u8 = 1;
const EXIT_USAGE: u8 = 2;

fn main() -> ExitCode {
    match cli::parse(std::env::args_os().skip(1)) {
        Ok(Request::Watch(plan)) => exit_code_of(supervisor::run(&plan)),
        Ok(Request::Run(selected)) => run_from_file(selected),
        Ok(Request::Help) => print_and_succeed(cli::USAGE),
        Ok(Request::Version) => print_and_succeed(cli::VERSION),
        Err(error) => {
            report::error(&format!("{error}\n\n{}", cli::USAGE));
            ExitCode::from(EXIT_USAGE)
        }
    }
}

fn run_from_file(selected: Selected) -> ExitCode {
    let plan = match config_file::load(&selected.config, &selected.names) {
        Ok(plan) => Plan { options: selected.options, ..plan },
        Err(error) => {
            report::error(&error);
            return ExitCode::from(EXIT_USAGE);
        }
    };
    exit_code_of(enter_directory_of(&selected.config).and_then(|()| supervisor::run(&plan)))
}

/// Paths in the file and the commands are relative to it.
fn enter_directory_of(file: &Path) -> Result<(), Box<dyn Error>> {
    match file.parent().filter(|directory| !directory.as_os_str().is_empty()) {
        Some(directory) => std::env::set_current_dir(directory)
            .map_err(|error| format!("cannot enter {directory:?}: {error}").into()),
        None => Ok(()),
    }
}

fn exit_code_of(result: Result<u8, Box<dyn Error>>) -> ExitCode {
    ExitCode::from(result.unwrap_or_else(|error| {
        report::error(&error.to_string());
        EXIT_FAILURE
    }))
}

fn print_and_succeed(text: &str) -> ExitCode {
    // `println!` panics when the reader is gone, as in `ripple-watch --help | head -1`.
    let _ = writeln!(std::io::stdout(), "{text}");
    ExitCode::SUCCESS
}
