# ripple-watch

Dosya değişince komutu yeniden çalıştırır.

## Requirements

- Rerun a command when files under given paths change.
- Debounce bursts, respect `.gitignore`, allow extra ignore patterns.
- Terminate the previous run's whole process group before the next one starts, with SIGKILL after a grace period.
- Changes made while the command runs are not lost.

## Done

Every check in `CLAUDE.md` passes, the program was run and its output seen, the README is complete, and a pull request to `main` is open with its CI green.
