# Changelog

## 0.2.0

- The licence is Apache-2.0 instead of MIT
- A setup program for Windows and a `.deb` package for Debian and Ubuntu
- The Mac package also runs on Macs with an Intel processor.
- A package for Windows (x86_64). Shell commands run with `cmd`, and a job object ends everything that a command started. `--reload-signal` does not exist there.
- Installation with Homebrew and Scoop.

## 0.1.0

First version.

- Reruns a command when files change, after a short quiet period, and first stops every process of the previous run.
- Respects `.gitignore`, `.git/info/exclude` and the global git settings, and ignores the temporary files of editors.
- `--on-busy` restarts, queues or ignores when a change arrives during a run. `--reload-signal` signals the command instead.
- Notices a command that restarts itself by writing to a watched file, names the file and slows down.
- Hands changed files over in an environment variable or as `{path}`, `{dir}` and `{name}`, never through a shell.
- `ripple-watch.toml` holds several named rules that run side by side or in order. `init` writes a first one, `check` looks for mistakes.
- Commands after a success or a failure, desktop notifications, quiet output, a time limit and a summary of the latest runs.
- Filters by extension and by kind of change, polling for network drives, `--list` and `--explain`.
- Single keys to run again, pause, clear, sum up and quit.
- A JSON event log and completion for bash, zsh and fish.
