mod changed_paths;
mod cli;
mod debounce;
mod ignore_rules;
mod keyboard;
mod loop_guard;
mod process;
mod report;
mod runner;
mod session;
mod start_mark;
mod suggestion;
mod watcher;

use std::io::Write;
use std::process::ExitCode;

use cli::Request;

const EXIT_FAILURE: u8 = 1;
const EXIT_USAGE: u8 = 2;

fn main() -> ExitCode {
    let config = match cli::parse(std::env::args_os().skip(1)) {
        Ok(Request::Watch(config)) => config,
        Ok(Request::Help) => return print_and_succeed(cli::USAGE),
        Ok(Request::Version) => return print_and_succeed(cli::VERSION),
        Err(error) => {
            report::error(&format!("{error}\n\n{}", cli::USAGE));
            return ExitCode::from(EXIT_USAGE);
        }
    };
    match session::run(&config) {
        Ok(exit_code) => ExitCode::from(exit_code),
        Err(error) => {
            report::error(&error.to_string());
            ExitCode::from(EXIT_FAILURE)
        }
    }
}

fn print_and_succeed(text: &str) -> ExitCode {
    // `println!` panics when the reader is gone, as in `ripple-watch --help | head -1`.
    let _ = writeln!(std::io::stdout(), "{text}");
    ExitCode::SUCCESS
}
