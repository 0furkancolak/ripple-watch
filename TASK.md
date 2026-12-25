# ripple-watch

Dosya değişince komutu yeniden çalıştırır.

## Requirements

- Rerun a command when files under given paths change.
- Debounce bursts, respect `.gitignore`, allow extra ignore patterns.
- Terminate the previous run's whole process group before the next one starts, with SIGKILL after a grace period.
- Changes made while the command runs are not lost.
- Notice a command that restarts itself by writing to a watched file, also when its changes are reported late. Name the file, suggest the `-i` pattern and slow down with growing pauses, without holding up a user who saves often.
- `--on-busy restart|queue|ignore` decides what a change does while the command runs. The default is `restart`.
- `--clear` clears the terminal before a run, `--postpone` waits for the first change, `--exts rs,toml` limits the files.
- Hand the changed paths to the command in an environment variable of limited size.
- In a terminal, Enter runs the command again without taking its stdin. Show how long a run took.
- `--wait-for-removed` waits for a removed directory to come back instead of exiting.
- Never print the command's arguments in status lines.
- `ripple-watch.toml` holds several named rules, each with its own paths, extensions and command. `run [NAME...]` starts them, side by side or in order, with names and colours in the output.
- `--on-success` and `--on-failure` run a command after a run, `--notify` shows a desktop notification.
- `{path}`, `{dir}` and `{name}` hand changed files over as arguments that never pass through a shell.
- Keys: Enter runs again, `p` pauses, `c` clears, `s` sums up, `q` quits, `h` helps.
- `--quiet` shows the output of failures only. `--summary` shows the latest runs, their results and the trend of their duration.
- `--poll` for network drives, `--events` for kinds of change, `--list` and `--explain` for what is watched and why.
- `--signal` chooses the stop signal, `--reload-signal` signals the command instead of restarting it, `--timeout` ends long runs.
- `init` writes a first file, `check` looks for mistakes, `completions` supports bash, zsh and fish, `--json` logs events.
- Stopping the process group and slowing loops down work in every one of these ways and are tested. Arguments appear neither in status lines nor in the log.

## Done

Every check in `CLAUDE.md` passes, the program was run and its output seen, the README is complete, and a pull request to `main` is open with its CI green.
