# touchstone-ci

Yeni commit'te testleri yalıtılmış çalıştırır.

## Requirements

- Watch a branch of a local git repository for new commits and export each commit into a fresh temporary directory, without touching the user's working tree.
- Run the steps from a TOML file in a Docker container with no network by default and with memory, CPU, process and time limits.
- Keep a log and a result per commit; list past runs; stop at the first failed step.
- Clean up only containers it created, identified by its own label, also after Ctrl-C and timeouts.
- Keep the container runner behind a small trait so the logic is tested without Docker. If Docker is not available in the environment, say plainly that the real run was not tested.

## Done

Every check in `CLAUDE.md` passes, the program was run and its output seen, the README is complete, and a pull request to `main` is open with its CI green.
