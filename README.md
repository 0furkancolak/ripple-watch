<div align="center">

<img src="assets/logo/logo.svg" width="112" alt="">

<h1>Ripple Watch</h1>

Runs your command again when files change, and first stops every process that the previous run left behind.

[Website](https://ripple-watch.nafru.com/en/) | [Download](https://github.com/0furkancolak/ripple-watch/releases/latest) | [Sponsor](https://github.com/sponsors/nafrucom)

English | [Türkçe](README.tr.md) | [Deutsch](README.de.md)

[![Release](https://img.shields.io/github/v/release/0furkancolak/ripple-watch)](https://github.com/0furkancolak/ripple-watch/releases/latest)
[![CI](https://github.com/0furkancolak/ripple-watch/actions/workflows/ci.yml/badge.svg)](https://github.com/0furkancolak/ripple-watch/actions/workflows/ci.yml)
[![Licence](https://img.shields.io/badge/Licence-Apache--2.0-blue)](LICENSE)

</div>

![Ripple Watch runs a Python script, notices a changed file, runs the script again and sums up both runs](docs/ekran.png)

## Why

Save, switch to the terminal, arrow up, Enter, all day long. A watcher takes this over, but when the command starts a server, the old process can stay behind and the port is taken. A command that writes to a watched file even ends up in an endless loop.

Before each run, Ripple Watch stops the whole process group of the previous one, children included. It also notices a command that triggers itself, names the file and slows down.

## Features

- **Frees the port.** The old server and its child processes are gone before the new one starts.
- **Respects `.gitignore`.** Build output starts no run, and neither do temporary files of editors. `--explain` says why a path is watched or not.
- **Collects changes.** Several saves in a row lead to one run.
- **Hands over the changed files.** `{path}` puts each one into the command as its own argument, without a shell in between.
- **Several rules in one file.** Tests, docs and a server can run side by side or in a fixed order from `ripple-watch.toml`.
- **Your choice during a run.** A change restarts the command, waits for its end or is ignored. `--reload-signal` tells a server to reload instead.
- **Reacts to the result.** Commands after a success or failure, a time limit, output only for failures, and events as JSON lines.

## Install

**macOS and Linux**, with [Homebrew](https://brew.sh):

```sh
brew install 0furkancolak/tap/ripple-watch
```

**Windows**, with [Scoop](https://scoop.sh):

```powershell
scoop bucket add 0furkancolak https://github.com/0furkancolak/scoop-bucket
scoop install ripple-watch
```

**Installers and archives** are on [the page of the latest release](https://github.com/0furkancolak/ripple-watch/releases/latest):

| System | File |
| --- | --- |
| Windows (x86_64) | `-setup.exe`, installs for your user and adds the program to `PATH` |
| Debian and Ubuntu (x86_64) | `.deb` |
| Other Linux (x86_64, glibc 2.35 or newer) | `.tar.gz` |

The Mac package is signed and notarized by Apple. The Windows files are not signed, so Windows warns when you open a copy you downloaded by hand. You can check a download against the `SHA256SUMS` file on the same page.

**From source**, with Rust 1.91 or newer:

```sh
git clone https://github.com/0furkancolak/ripple-watch
cd ripple-watch
cargo install --locked --path .
```

## Quick start

```sh
ripple-watch cargo test                          # run the tests on every change
ripple-watch -w src -- cargo run                 # watch only src and restart the program
ripple-watch --exts rs -- rustfmt {path}         # format only the file that changed
ripple-watch -- sh -c 'make && ./app'            # use && or | through a shell
ripple-watch --explain target/debug              # why is this path not watched?
ripple-watch init                                # write a first ripple-watch.toml
```

`ripple-watch run` starts all rules of that file, and `ripple-watch check` looks for mistakes in it. A rule looks like this:

```toml
[[rule]]
name = "test"
watch = ["src", "tests"]
exts = ["rs"]
command = ["cargo", "test"]
```

In the terminal, a single key is enough:

| Key | Action |
| --- | --- |
| Enter | Runs the command again at once |
| `p` | Pauses, and goes on when pressed again |
| `s` | Sums up the latest runs |
| `c` | Clears the terminal |
| `q` | Stops the command and quits |

## Limits

- **On Windows, a changed file name can count as code.** `cmd` inserts `%RIPPLE_WATCH_CHANGED_PATHS%` into the text of a command, so a file with `&` in its name could run something. `{path}` as an argument is safe.
- A program that takes its arguments for code, such as `ssh`, `eval` or `find -exec`, is not safe with `{path}` on any system.
- The command gets no input from the keyboard.
- On macOS and Linux, processes that move to another group, for example with `setsid`, cannot be stopped.
- Finding loops is a guess based on timing. A command whose duration varies a lot may not be noticed.
- Symbolic links to directories are not followed. You can pass their target with `-w`.
- A changed `ripple-watch.toml` counts only after a restart.
- Nobody has checked yet that a `--notify` message really appears on the screen, and `--poll` was not tried on a real network drive.
- **Nobody has used it by hand on Windows yet.** The tests run there on a Windows Server 2022 machine of GitHub. The Intel half of the Mac package was only started with Rosetta, never used on a real Intel Mac.

The [full list](docs/usage.md#limits) also covers network drives, very large trees and what is missing on Windows.

## Documentation

- [Usage](docs/usage.md): every option, the settings file, keys, changed paths, hooks, Windows, exit codes, how it works and the full list of limits.
- [Changelog](CHANGELOG.md)
- [Security policy](SECURITY.md)

## Contributing

Bug reports and ideas are welcome as [issues](https://github.com/0furkancolak/ripple-watch/issues). Before you send a change, please run `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings` and `cargo test --locked`. Security problems do not belong in a public issue. [SECURITY.md](SECURITY.md) describes how to report them privately.

## Support

Ripple Watch is free. If it helps you, you can support the work through [GitHub Sponsors](https://github.com/sponsors/nafrucom), and every feature stays free either way.

## Licence

[Apache-2.0](LICENSE). The licences of the included libraries are in [THIRD_PARTY_LICENSES.txt](THIRD_PARTY_LICENSES.txt).

Made by [Nafru](https://nafru.com). For anything else, use the [contact page](https://nafru.com/en/contact).
