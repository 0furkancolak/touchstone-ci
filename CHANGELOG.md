# Changelog

## 0.1.0

First version.

- Test every new commit of one or more local branches in a Docker container without network and with memory, CPU, process, time and disk limits.
- Steps from a TOML file, in one or several images, with conditions and kept artifacts.
- Parallel runs, retries after Docker problems, and cleanup that only touches its own containers.
- Results: `list` (also as JSON), `log`, `status`, `stats`, an HTML report and a live terminal screen.
- `init`, `check`, `rerun`, `prune` and `clean` commands.
- Local settings for a notify command, read-only caches, parallel jobs and automatic deletion of old results.
