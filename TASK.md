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

## Done

Every check in `CLAUDE.md` passes, the program was run and its output seen, the README is complete, and a pull request to `main` is open with its CI green.
