<p align="center"><img src="assets/logo/logo.svg" width="160" alt="ripple-watch logo: a page falls into water and sends out ripples"></p>

# ripple-watch

[Türkçe](README.md) (the full documentation)

Reruns a command when files change. It respects `.gitignore`, and before each run it stops every process that the previous run left behind, so servers and their children do not pile up. A command that keeps restarting itself by writing to a watched file is noticed and slowed down.

## Installation

**macOS and Linux**, with [Homebrew](https://brew.sh). The Mac package runs on Apple Silicon and Intel:

```sh
brew install 0furkancolak/tap/ripple-watch
```

**Windows**, with [Scoop](https://scoop.sh):

```powershell
scoop bucket add 0furkancolak https://github.com/0furkancolak/scoop-bucket
scoop install ripple-watch
```

Installers are on [the page of the latest release](https://github.com/0furkancolak/ripple-watch/releases/latest): `-setup.exe` for Windows, `.deb` for Debian and Ubuntu. The Windows file is not signed, so Windows warns when it is opened.

**From a package:** the [Releases](https://github.com/0furkancolak/ripple-watch/releases) page has archives for macOS (Apple Silicon and Intel), Linux (x86_64, glibc 2.35 or newer) and Windows (x86_64), and `SHA256SUMS`. Unpack one and copy `ripple-watch` to a directory in your `PATH`. The Mac package is signed and approved by Apple. The Windows package is not signed, so Windows warns when a copy downloaded by hand is opened.

**From source:** with [Rust](https://rustup.rs) 1.91 or newer, in a copy of this repository:

```sh
cargo install --locked --path .
```

## Examples

```sh
ripple-watch cargo test
ripple-watch -w src -w Cargo.toml -- cargo run
ripple-watch --exts rs,toml --on-busy queue --clear cargo test
ripple-watch --exts rs -- rustfmt {path}
ripple-watch --quiet --notify --on-failure 'echo "code: $RIPPLE_WATCH_EXIT_CODE"' cargo test
ripple-watch --explain target/debug
```

The command runs directly. For `&&`, `|` or `*`, use `sh -c '...'`, or `cmd /c "..."` on Windows. In a terminal, Enter runs it again, `p` pauses, `s` sums up, `c` clears, `q` quits and `h` shows the keys. `ripple-watch --help` lists all options.

Several rules fit into a `ripple-watch.toml`:

```toml
order = "parallel"            # or "sequential"

[[rule]]
name = "test"
watch = ["src", "tests"]
exts = ["rs"]
command = ["cargo", "test"]

[[rule]]
name = "docs"
watch = ["docs"]
command = "make html && echo done"
```

```sh
ripple-watch init             # writes a first file
ripple-watch check            # looks for mistakes without running anything
ripple-watch run              # all rules
ripple-watch run docs         # only this one
```

## Windows

- `cmd` runs commands and hooks that are written as a text, so they are written for it (`%RIPPLE_WATCH_EXIT_CODE%`) and have to fit on one line.
- **`cmd` puts `%RIPPLE_WATCH_CHANGED_PATHS%` into the text of the command, so a file with `&` in its name could run code.** Pass files as arguments with `{path}`, or read the variable inside of the program, as in `$env:RIPPLE_WATCH_CHANGED_PATHS`.
- The command is asked to end with Ctrl+Break and killed after `--grace`. A job object holds everything that it started, so nothing is left behind, even if ripple-watch itself is killed.
- **Missing there:** `--reload-signal`, all signals except `TERM` (Ctrl+Break) and `KILL`, completion for PowerShell, and single keys in the window of Git Bash (mintty). The keys work in Windows Terminal, PowerShell and `cmd`.
- The tests run on a Windows Server 2022 machine of GitHub, but nobody has used the program there by hand. Closing the console window, colours and clearing the screen were not tried.
- While ripple-watch runs, Windows does not let you move or rename the directories around a watched one.
- Output that is not UTF-8 is shown with `�` in a console if the rules run in parallel or with `--quiet`.

## Limits

- **Tried on macOS 27.3, Apple M4:** the tests, watching with FSEvents, stopping processes, the keys in a pseudo terminal, completion in bash 3.2 and loading the completion in zsh. Not tried there: a case-sensitive APFS volume, unreadable directories of other users, fish and installing a finished package. The Intel half of the package ran with Rosetta, not on a real Intel Mac. Nobody has checked yet that a desktop notification really appears, and no real network drive was tried.
- zsh, the default shell on macOS, takes `{name}` in `echo {name} > file` as a part of the redirection. Quotes help: `echo '{name}' > file`.
- The command gets no input from the keyboard.
- On macOS and Linux, processes that move to another process group, for example with `setsid`, cannot be stopped.
- Finding loops is a guess based on timing. A command whose duration varies a lot may not be noticed.
- Symbolic links to directories are not followed. You can pass their target with `-w`.
- A changed `ripple-watch.toml` counts only after a restart.
- Status lines name only the program, because arguments may hold secrets.

The [Turkish documentation](README.md#sınırlar) has the full list.

## License

[Apache-2.0](LICENSE). The licenses of the included libraries are in [THIRD_PARTY_LICENSES.txt](THIRD_PARTY_LICENSES.txt). Please report security problems as described in [SECURITY.md](SECURITY.md).
