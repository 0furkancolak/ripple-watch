# Ripple Watch: usage

[Main page](../README.md) | [Türkçe](usage.tr.md)

## Running it

```sh
ripple-watch cargo test
ripple-watch -w src -w Cargo.toml -- cargo run
ripple-watch -i '*.log' -i 'tmp/' -- sh -c 'make && ./app'
ripple-watch --exts rs,toml --on-busy queue --clear cargo test
```

The command is started directly, without a shell in between. If you need `&&`, `|` or `*`, you can use `sh -c '...'`, or `cmd /c "..."` on Windows.

**What to watch**

| Option | Meaning | Default |
| --- | --- | --- |
| `-w`, `--watch PATH` | File or directory to watch, repeatable | `.` |
| `-i`, `--ignore PATTERN` | Extra pattern in `.gitignore` syntax, repeatable | none |
| `--exts LIST` | Only files with these extensions, for example `rs,toml` | all |
| `--events LIST` | Only these kinds of change: `create`, `remove`, `change` | all |
| `--no-default-ignores` | Also watches temporary files of editors and `.DS_Store` | off |
| `--wait-for-removed` | If a watched directory is deleted, waits for its return instead of quitting | off |
| `--poll MS` | Looks at the files at this interval instead of using system notifications, for network drives (at least 50) | off |

**When and how to run**

| Option | Meaning | Default |
| --- | --- | --- |
| `--on-busy MODE` | What a change does while the command runs: `restart`, `queue`, `ignore` | `restart` |
| `--postpone` | Waits for a change before the first run | off |
| `--debounce MS` | Quiet time to wait for after the last change | 100 |
| `--signal NAME` | Signal that asks the command to end: `HUP`, `INT`, `QUIT`, `KILL`, `USR1`, `USR2`, `TERM`, `WINCH` | `TERM` |
| `--grace MS` | Time between this signal and SIGKILL | 5000 |
| `--timeout MS` | Stops a run that takes longer and counts it as failed | none |
| `--reload-signal NAME` | Sends this signal to the command instead of restarting it | none |
| `--clear` | Clears the terminal before every run, and does nothing if the output goes to a file | off |
| `--no-placeholders` | Passes `{path}`, `{dir}` and `{name}` to the command as they are | off |

**After a run**

| Option | Meaning | Default |
| --- | --- | --- |
| `--on-success SCRIPT` | Runs with `sh -c` when the command ended with 0 | none |
| `--on-failure SCRIPT` | Runs when the command ended in another way, timed out or could not be started | none |
| `--notify` | Shows a desktop notification for every failure and for the first success after it | off |
| `--quiet` | Shows the output of the command only if it fails | off |

**Options that also work with `run`**

| Option | Meaning |
| --- | --- |
| `--list` | Prints the watched files without running anything |
| `--explain PATH` | Says why a path is watched or not |
| `--summary` | Sums up the latest runs when it quits |
| `--json PATH` | Appends events to this file as lines of JSON, `-` is standard output |

The value of a long option can also be written as in `--watch=src`.

Output of `ripple-watch cargo run -q` in a Cargo project:

```text
[ripple-watch] running cargo
Hello, world!
[ripple-watch] command ended: exit status: 0 after 1.2s
[ripple-watch] changed "/home/me/demo/src/main.rs"
[ripple-watch] running cargo
Hello again!
[ripple-watch] command ended: exit status: 0 after 480.3ms
```

### The settings file

For several commands you can write rules into the file `ripple-watch.toml`. `ripple-watch init` creates a first file that fits the project and leaves an existing file alone.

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
on-busy = "queue"
command = "make html && echo ready"
on-failure = "echo \"code: $RIPPLE_WATCH_EXIT_CODE\""
```

```sh
ripple-watch run              # all rules
ripple-watch run docs         # only those named
ripple-watch run --config other/rules.toml
ripple-watch check            # checks paths, patterns and programs without running anything
```

- A command written as a list is started directly, one written as text runs with `sh -c` (`cmd /c` on Windows). The same is true for hooks.
- Paths and commands are relative to the directory of the settings file.
- The keys have the names of the long options: `watch`, `ignore`, `exts`, `events`, `wait-for-removed`, `poll`, `on-busy`, `postpone`, `debounce`, `signal`, `grace`, `timeout`, `reload-signal`, `clear`, `on-success`, `on-failure`, `notify`, `quiet`. The counterparts of those that start with `--no-` are `default-ignores = false` and `placeholders = false`. An unknown key is an error.
- In `parallel` mode the rules do not wait for each other, and every line of output starts with the name of its rule. The names are coloured on a terminal, which `NO_COLOR` turns off.
- In `sequential` mode only one command runs at a time, in the order of the file. A command that fails does not stop the next ones. If an earlier rule has to run, the running command of a later rule is stopped and started again when its turn comes, so a server at the end does not block a build. The command of a rule with `queue` or `ignore` is allowed to finish.
- `run`, `init`, `check` and `completions` are subcommands only as the first word. A program with the same name can be started with `ripple-watch -- run`.

### Keyboard

In a terminal a single key is enough:

| Key | Action |
| --- | --- |
| Enter | Runs again at once and stops the current run, whatever `--on-busy` says |
| `p` | Pauses while changes pile up. The second press runs once for all of them |
| `s` | Shows the number of successes, the median time and the trend of the last 20 runs |
| `c` | Clears the terminal |
| `q` | Stops the command and quits with code 0 |
| `h` | Shows the keys |

### A change while the command runs

- `restart`: the current run is stopped and a new one starts.
- `queue`: the current run finishes and then the command runs once more. A server that never ends is not restarted in this mode.
- `ignore`: the change is dropped.

Processes that the command left in the background do not make it busy. A hook that follows a run does.

With `--reload-signal HUP`, a running server reloads without being stopped. The signal goes only to the command itself and not to its child processes. If the command is not running, it is started. The option works only together with `restart`.

### Changed paths

The command receives the paths that caused the run in the environment variable `RIPPLE_WATCH_CHANGED_PATHS`, one full path per line.

```sh
ripple-watch --postpone --exts rs -- sh -c 'echo "$RIPPLE_WATCH_CHANGED_PATHS"'
```

- The list is empty for the first run and when you press Enter without a change. Deleted paths are on the list too.
- The paths of an interrupted run are added to the list of the next one.
- The list is limited to 32 KiB. If a path does not fit, a name contains a line end or a notification was missed, `RIPPLE_WATCH_TRUNCATED=1` is set.

The changed files can also be arguments of the command:

```sh
ripple-watch --exts rs -- rustfmt {path}
ripple-watch --exts md -- sh -c 'wc -w "$@"' sh {path}
```

- `{path}` is the full path, `{dir}` its directory and `{name}` the file name. An argument with a placeholder is written once for every file, and equal results are not repeated.
- The values do not pass through a shell, so names with spaces or `$(...)` do no harm. If a placeholder is written into the code of an interpreter such as `sh -c`, the program does not start and shows the correct form.
- Only files that exist are passed. Without a file to pass the command does not run, so the first run waits for a change too. Enter passes the last files again.
- zsh, the default shell of macOS, takes the word `{name}` in `echo {name} > file` as a part of the redirection and does not pass it on. When you redirect output, you can put the placeholder in quotes: `echo '{name}' > file`.

### Hooks

The scripts of `--on-success` and `--on-failure` receive the changed paths in the same variables, and the result in `RIPPLE_WATCH_EXIT_CODE` and `RIPPLE_WATCH_DURATION_MS`. The code is `128 + signal number` for a command ended by a signal, 124 for a timeout and 127 for a command that could not be started. A run interrupted by a change has no hook. A hook has its own process group too, is stopped before a new run, and `--timeout` applies to it as well.

### Seeing the watched files

```text
$ ripple-watch --list -w src
src/main.rs
$ ripple-watch --explain target/debug
target/debug: ignored, target matches "target/" in /home/me/demo/.gitignore
```

`--explain` ends with code 0 if the path is watched and 1 if it is not.

### JSON events

`--json events.jsonl` adds a line for each event: `started`, `ended`, `reloaded` and `hook-ended`. Arguments are not written to this file either.

```json
{"time_ms":1766650000000,"rule":"test","event":"started","program":"cargo","changed":["/home/me/demo/src/main.rs"],"truncated":false}
{"time_ms":1766650001200,"rule":"test","event":"ended","result":"failed","exit_code":101,"duration_ms":1200}
```

`result` is one of `succeeded`, `failed`, `timed-out`, `not-started` and `stopped`. To keep the events apart from the stdout of the command, `--json -` can be combined with `--quiet`.

### Shell completion

```sh
ripple-watch completions bash > ~/.local/share/bash-completion/completions/ripple-watch
ripple-watch completions fish > ~/.config/fish/completions/ripple-watch.fish
ripple-watch completions zsh > DIRECTORY/_ripple-watch   # DIRECTORY has to be in $fpath
```

### Windows

Commands and hooks written as text are run by `cmd`, the shell of Windows itself. The syntax is therefore different, and a command has to fit on one line:

```toml
[[rule]]
name = "docs"
watch = ["docs"]
command = 'make html && echo ready'
on-failure = 'echo code: %RIPPLE_WATCH_EXIT_CODE%'
```

- **Changed paths can count as code.** `cmd` writes the value of `%RIPPLE_WATCH_CHANGED_PATHS%` into the text of the command, so a file with `&` in its name can run a command. The safe way is to pass files as arguments with `{path}`, or to read the variable inside the program, for example `$env:RIPPLE_WATCH_CHANGED_PATHS` in PowerShell. `set RIPPLE_WATCH_CHANGED_PATHS` also shows the value safely.
- `.cmd` and `.bat` files such as `npm` work by their name without the extension.
- **Stopping:** the process group receives Ctrl+Break instead of SIGTERM, and everything that is left is ended after the `--grace` time. All processes started by the command are in a job object, so none stays behind even if ripple-watch is killed.
- `--signal` accepts only `TERM` (Ctrl+Break) and `KILL`. Windows has no reload signal, so `--reload-signal` is an error.

### Quitting

Status lines go to stderr, and the stdout of the command stays clean. Ctrl-C, Ctrl-\\, SIGTERM and SIGHUP first stop the command and then the program. The exit codes are:

- `128 + signal number` when ended by a signal, for example 130 for Ctrl-C.
- On Windows, 130 for Ctrl+C and 149 for Ctrl+Break.
- 0 with `q`.
- 2 for a wrong argument or settings file, or if `check` finds a problem.
- 1 if watching cannot be started or continued, for example because a watched path does not exist. If this happens to one rule, all are stopped.

If the command fails or cannot be started at all, for example because its name is misspelled, the program does not quit. It prints the state and waits for the next change.

## Installing from an archive

On macOS, `brew install 0furkancolak/tap/ripple-watch` installs the program. On Windows, the `-setup.exe` or Scoop does. For Linux there is also a `.tar.gz`. After unpacking it, copy the program to a directory on your `PATH`:

```sh
mkdir -p ~/.local/bin
cp ripple-watch-*/ripple-watch ~/.local/bin/
ripple-watch --version
```

## How it works

- **Watching:** the `notify` library uses inotify on Linux, FSEvents on macOS and ReadDirectoryChangesW on Windows. Watching starts before the first run. On Linux, ignored directories are not watched at all, and an unreadable directory causes a warning and is passed over. On macOS, changes in your own unreadable directories are reported as well. For a single file the directory above it is watched, so an editor that replaces the file does not end the watching.
- **Ignoring:** the order of precedence is the `-i` patterns, the `.gitignore` files from the nearest one up to the root of the repository, `.git/info/exclude`, and the global git settings. `.git` is always ignored. A changed `.gitignore` counts at once, and broken lines are skipped with a warning. If `core.ignorecase` is on in the repository (usually the case on macOS), the patterns in these files do not tell upper and lower case apart, as in git. The `-i` patterns are relative to the directory where the program was started, and `!pattern` takes a file back in. A path named with `-w` is never ignored itself.
- **Ignored by default:** temporary files that editors leave do not start a run. These patterns come before the `.gitignore` files. `--no-default-ignores` turns all of them off, and for example `-i '!*~'` a single one.
  - vim: `.*.sw[l-px]`, `.sw[l-px]` (swap files such as `.swp`, `.swo` and `.swx`), `.*.swpx`, `.swpx` and `4913`
  - backups: `*~`
  - emacs: `.#*` and `#*#`
  - macOS: `.DS_Store`
- **Collecting:** changes in quick succession lead to one run. If they never stop, the wait is at most ten quiet times long.
- **Polling:** with `--poll`, the size, times and inode number of the files are compared with the last look. There is also a look just before every run, so a wrong clock on the server does not change the result. Files in an unreadable directory do not count as deleted.
- **Kind of change:** `--events` does not rely on the kind reported by the system. It compares whether the file was known before and whether it exists now. Editors that save through a temporary file therefore count as `change` too. A renamed file is one `remove` and one `create`.
- **Rules:** every rule runs in its own thread with its own watcher.
- **Loop protection:** a command that writes to a watched file in every run restarts itself. This is suspected when six runs in a row are interrupted by the same file, always the same time after their start. For commands that create a file with a new name each time, the number is ten. The next run is then held back for 1 second. The command is not running during this time, so a change that arrives must come from you, and the wait ends at once. If the loop goes on, a warning names the file and a fitting `-i` pattern (or the `ignore` setting for rules), and the wait doubles each time up to 30 seconds. Loops caused by hooks, by the reload signal and by rules that trigger each other are caught in the same way.
- **Stopping:** the command starts in its own process group. Before a new run the group receives SIGTERM, or the signal chosen with `--signal`, and SIGKILL when the time is up. Even if the command ended by itself, the processes it left behind are stopped. The counterpart on Windows is described under [Windows](#windows).
- **No lost change:** only changes that happened before a new run started do not cause another run, because that run already sees them. If a notification arrives late, which can happen on macOS, the time of change of the file is compared with the start of the run. A command that writes a file while it is being stopped therefore does not restart itself forever.

## Development

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

The steps for packaging and releases are in [docs/YAYIN.md](YAYIN.md) (in Turkish), and changes are recorded in [CHANGELOG.md](../CHANGELOG.md). Security problems can be reported as described in [SECURITY.md](../SECURITY.md).

## Limits

- **Tried on macOS:** the tests and the program were run on macOS 27.3, Apple M4. Watching with FSEvents, stopping processes, the keys in a pseudo terminal, Ctrl-Z and the background, completion in bash 3.2 and loading the completion in zsh were tried. A case-sensitive APFS disk, unreadable directories of another user, fish and installing the ready package were not tried. The Intel half of the Mac package was only started with Rosetta, never used on a real Intel Mac.
- **Tried on Windows:** the tests run on a Windows Server 2022 machine of GitHub, and nobody has used the program there by hand. Stopping processes, `cmd`, file notifications, polling and the keys in a console were tried. Closing the console window, colours and clearing the screen were **not tried**.
- **Missing on Windows:** `--reload-signal`, signals other than `TERM` and `KILL`, a completion script for PowerShell, and single keys in the Git Bash window (mintty). The keys work in Windows Terminal, PowerShell and `cmd` windows.
- On Windows, the directories above a watched directory cannot be moved or renamed while the program runs, and the directory where it was started cannot be deleted.
- On Windows, characters such as Turkish letters in command output that is not UTF-8 appear as `�` in the console in `parallel` mode and with `--quiet`.
- **It was not confirmed that a desktop notification appears on the screen.** `--notify` calls `notify-send` on Linux, `osascript` on macOS and `powershell.exe` on Windows. The tests use a stand-in program. The real `osascript` on macOS and the real PowerShell on Windows were called too, but nobody looked whether the notification appeared.
- **No real network drive was tried.** `--poll` was tried on a local disk with system notifications turned off. On a file system that stores times only in seconds, a second change in the same second and of the same size may not be seen.
- Polling walks the whole tree every time. For large trees you may have to choose a longer interval.
- If the settings file changes while the program runs, the rules are not renewed and you have to restart it. With `run`, the options of a rule cannot be changed on the command line.
- In parallel mode the commands do not write to the terminal directly. Most programs then turn off their own colours, and output is not visible before the end of its line. `clear` clears the output of all rules.
- `--quiet` keeps at most the last 1 to 2 MiB of the output. The output of a command that never ends or is interrupted is not shown.
- The check for placeholders knows the common interpreters. Passing file names to other programs that take an argument for code, such as `ssh`, `eval` or `find -exec`, is not safe.
- Arguments that look like a placeholder, such as `jq '{name}'`, need `--no-placeholders`.
- If `--reload-signal` arrives before the command is ready to handle the signal, it can end the command. The next change starts it again.
- The completion in fish suggests options of ripple-watch even after the watched command. Names of rules are not completed.
- The JSON file does not shrink and is not rotated by itself.
- The loop protection is a guess based on timing. The loop of a command whose duration varies a lot can be noticed late or not at all. On a very busy computer this can also happen with short commands. Another program that interrupts every run at the same moment can be taken for a loop too.
- With `--exts`, a directory that is moved out of the watched directory does not start a run.
- On Linux and macOS, processes that open their own session with `setsid` or move to another process group cannot be stopped. Processes that run with the rights of another user (for example with `sudo`) may not be stoppable either, and a warning is printed.
- On Linux and macOS, `ripple-watch` cannot stop the command if it is itself killed with SIGKILL.
- Status lines show only the name of the program. Arguments are left out because they can contain secret values.
- The command gets no input from the keyboard, its stdin is empty. ripple-watch reads the keys that you press in the terminal.
- Subdirectories behind symbolic links are not watched. You can give the target of the link with `-w`.
- If a watched directory or one above it is deleted, moved or replaced, the program fails and quits within about a second. With `--wait-for-removed` it waits, but the directory still has to exist when the program starts.
- An extra run can start if the notification for a file written during the shutdown arrives more than 2 seconds after the new run began, or if the file system stores times of change only in seconds. If this repeats, the loop protection slows it down. Writing during the shutdown was tried with the real FSEvents, and no extra run started. A delay of more than 2 seconds was tried only with a test source that holds notifications back on purpose.
- On Linux, if a `.gitignore` above the watched directory or the global git settings change so that a directory is no longer ignored, that directory is watched only after a restart. The same is true for directories that are made readable later.
- On Linux every watched directory takes a part of the inotify limit. For very large trees you may have to raise `fs.inotify.max_user_watches`.
- On network file systems, changes made by other machines may not be reported, which is what `--poll` is for. Without polling, if the clock of the server is behind, changes in the first 2 seconds of a run can be missed.
- `.git/info/exclude` is not read in submodules and worktrees.
