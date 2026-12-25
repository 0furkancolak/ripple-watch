<p align="center"><img src="assets/logo/logo.svg" width="160" alt="ripple-watch logo: a page falls into water and sends out ripples"></p>

# ripple-watch

[Türkçe](README.md) (the full documentation)

Reruns a command when files change. It respects `.gitignore`, and before each run it stops every process that the previous run left behind, so servers and their children do not pile up. A command that keeps restarting itself by writing to a watched file is noticed and slowed down.

## Installation

**From a package:** once a version is released, the [Releases](https://github.com/0furkancolak/ripple-watch/releases) page has a `.zip` for macOS (Apple Silicon) and a `.tar.gz` for Linux (x86_64, glibc 2.35 or newer). Unpack it and copy `ripple-watch` to a directory in your `PATH`. If Apple has not checked the package, macOS may block the program. If you trust the download, `xattr -d com.apple.quarantine ripple-watch` removes the block (not tried on a Mac).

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

The command runs directly. For `&&`, `|` or `*`, use `sh -c '...'`. In a terminal, Enter runs it again, `p` pauses, `s` sums up, `c` clears, `q` quits and `h` shows the keys. `ripple-watch --help` lists all options.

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

## Limits

- **Tried on macOS 27.3, Apple M4:** the tests, watching with FSEvents, stopping processes, the keys in a pseudo terminal, completion in bash 3.2 and loading the completion in zsh. Not tried there: a case-sensitive APFS volume, unreadable directories of other users, fish and installing a finished package. Nobody has checked yet that a desktop notification really appears, and no real network drive was tried. Windows is not supported.
- zsh, the default shell on macOS, takes `{name}` in `echo {name} > file` as a part of the redirection. Quotes help: `echo '{name}' > file`.
- The command gets no input from the keyboard.
- Processes that move to another process group, for example with `setsid`, cannot be stopped.
- Finding loops is a guess based on timing. A command whose duration varies a lot may not be noticed.
- Symbolic links to directories are not followed. You can pass their target with `-w`.
- A changed `ripple-watch.toml` counts only after a restart.
- Status lines name only the program, because arguments may hold secrets.

The [Turkish documentation](README.md#sınırlar) has the full list.

## License

[MIT](LICENSE). The licenses of the included libraries are in [THIRD_PARTY_LICENSES.txt](THIRD_PARTY_LICENSES.txt). Please report security problems as described in [SECURITY.md](SECURITY.md).
