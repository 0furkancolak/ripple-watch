mod change_kinds;
mod changed_paths;
mod cli;
mod completions;
mod config_file;
mod debounce;
mod event_log;
mod file_facts;
mod history;
mod ignore_rules;
mod inspection;
mod json;
mod keyboard;
mod label;
mod launch;
mod loop_guard;
mod notification;
mod options;
mod os_text;
mod outcome;
mod output;
mod placeholders;
mod process;
mod report;
mod resolved_path;
mod rule;
mod runner;
mod session;
mod shared;
mod signal;
mod start_mark;
mod starter_file;
mod suggestion;
mod supervisor;
mod system_events;
mod terminal;
mod walk;
mod watcher;

use std::error::Error;
use std::io::Write;
use std::path::Path;
use std::process::ExitCode;

use cli::{Request, Selected};
use rule::{Plan, Purpose};

const EXIT_SUCCESS: u8 = 0;
const EXIT_FAILURE: u8 = 1;
const EXIT_USAGE: u8 = 2;

fn main() -> ExitCode {
    match cli::parse(std::env::args_os().skip(1)) {
        Ok(Request::Watch(plan)) => exit_code_of(serve(&plan)),
        Ok(Request::Run(selected)) => run_from_file(selected),
        Ok(Request::Init) => write_starter_file(),
        Ok(Request::Check(config)) => check_file(&config),
        Ok(Request::Completions(shell)) => print_and_succeed(&completions::script_for(shell)),
        Ok(Request::Help) => print_and_succeed(cli::USAGE),
        Ok(Request::Version) => print_and_succeed(cli::VERSION),
        Err(error) => {
            report::error(&format!("{error}\n\n{}", cli::USAGE));
            ExitCode::from(EXIT_USAGE)
        }
    }
}

fn run_from_file(selected: Selected) -> ExitCode {
    let invoked_from = std::env::current_dir();
    let mut plan = match config_file::load(&selected.config, &selected.names) {
        Ok(plan) => Plan { options: selected.options, ..plan },
        Err(error) => {
            report::error(&error);
            return ExitCode::from(EXIT_USAGE);
        }
    };
    // The paths in the file are relative to it, those on the command line are not.
    if let Ok(directory) = invoked_from {
        plan.options.resolve_paths(&directory);
    }
    exit_code_of(enter_directory_of(&selected.config).and_then(|()| serve(&plan)))
}

fn serve(plan: &Plan) -> Result<u8, Box<dyn Error>> {
    match &plan.options.purpose {
        Purpose::Watch => supervisor::run(plan),
        Purpose::List => inspection::list(plan),
        Purpose::Explain(path) => inspection::explain(plan, path),
    }
}

fn write_starter_file() -> ExitCode {
    match starter_file::write() {
        Ok(()) => {
            report::info(&format!(
                "wrote {}, you can start it with ripple-watch run",
                config_file::DEFAULT_NAME
            ));
            ExitCode::SUCCESS
        }
        Err(error) => {
            report::error(&format!("cannot write {}: {error}", config_file::DEFAULT_NAME));
            ExitCode::from(EXIT_FAILURE)
        }
    }
}

fn check_file(config: &Path) -> ExitCode {
    let plan = match config_file::load(config, &[]) {
        Ok(plan) => plan,
        Err(error) => {
            report::error(&error);
            return ExitCode::from(EXIT_USAGE);
        }
    };
    exit_code_of(enter_directory_of(config).map(|()| match inspection::check(&plan) {
        true => EXIT_SUCCESS,
        false => EXIT_USAGE,
    }))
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
