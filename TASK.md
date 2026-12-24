# touchstone-ci

Yeni commit'te testleri yalıtılmış çalıştırır.

## Requirements

- Watch a branch of a local git repository for new commits and export each commit into a fresh temporary directory, without touching the user's working tree.
- Run the steps from a TOML file in a Docker container with no network by default and with memory, CPU, process and time limits.
- Keep a log and a result per commit; list past runs; stop at the first failed step.
- Clean up only containers it created, identified by its own label, also after Ctrl-C and timeouts.
- Keep the container runner behind a small trait so the logic is tested without Docker. If Docker is not available in the environment, say plainly that the real run was not tested.

- Watch several branches; optionally test only the newest commit when several arrive together.
- Retry a commit a limited number of times, with growing waits, when Docker itself was the problem.
- Show step output live on request, print results as JSON, and tell a commit's result by exit code.
- Delete old results on request, with a dry run first, without touching a run in progress.
- Run an optional notify command after a result, and mount optional read-only caches. Both come only from the user's local settings, never from a commit.

## Done

Every check in `CLAUDE.md` passes, the program was run and its output seen, the README is complete, and a pull request to `main` is open with its CI green.
