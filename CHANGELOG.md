# Changelog

Notable changes to zub. Releases before this file was started are recorded in
the git history and the `v*` tags.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.6.0] - 2026-12-06

### Fixed

- `new --local` now creates the command in the project's existing `.<name>/libexec` (the nearest one above the current directory, the same one `$ZUB_LOCAL_ROOT` finds) instead of always in `<cwd>/.<name>/libexec`. Previously, running it from a subdirectory created a new `.<name>` there, which then shadowed the project's local commands for that subtree. It also honors a custom local entry in `command_roots`, and errors when none is configured.
- A relative `root` in `zub.yml` is now resolved against the config file's directory. Previously it was taken against the current directory and then joined onto itself when expanding `$ZUB_ROOT`, so no commands were found.
- `new` rejects command names that would land outside the command root or never be discovered: absolute paths, `..`, empty name parts, and names starting with `.`.
- The shell integration from `init` now works when the program's path contains spaces, quotes, or `$`: every path it prints is single-quoted. Previously such a path broke `fpath`, the completion `source` line, or the wrapper's `zub -C` call.
- The zsh function from `init` now forwards empty arguments (`rush cmd ""`); it used unquoted `$@`, which zsh drops empty words from. Re-run `init` (or open a new shell) to pick up the fixed wrapper.
- `source` now runs `$PAGER` through the shell, so a pager with arguments (`PAGER="less -R"`) works instead of failing with "failed to exec". `bat`, when installed, is still preferred; it pages through `$PAGER` itself.

### Changed

- zub now uses the Rust 2024 edition, so building from source requires Rust 1.88 or later (declared as `rust-version` in `Cargo.toml`). zub's own process environment is no longer modified: the `ZUB_*` and `COMP_*` variables are set only on the child processes it runs.
- `new` accepts a nested name as separate words (`new db migrate`) as well as a path (`new db/migrate`).
- `new` generates `usage: $0` instead of hardcoding the program and command name, so the usage line stays correct if the file is renamed or moved. The `summary` and `help` keys are now commented-out examples rather than placeholder text, so a new command lists as `(no summary)` in `help` until you document it. Generated scripts also start with `set -euo pipefail`.
- `zub-scaffold` writes a `zub.yml` with only `name` set; `version`, `description`, and `command_roots` (with its defaults) appear as commented-out examples. Previously it set `description: your description`, which showed up in `help`. Existing programs are unaffected unless regenerated with `--regenerate`.

## [0.5.0] - 2026-10-27

### Fixed

- `eval: true` now works for nested commands (`libexec/db/cd`, run as `<name> db cd`), not just top-level ones. The `init` wrapper matches each argument against the command tree, so only the eval command's full name is eval'd. Previously a nested eval command ran normally, and its last name part (`cd`) was wrongly treated as a top-level eval command. Re-run `init` (or open a new shell) to pick up the new wrapper.

### Changed

- `commands` lists nested commands by their full name (`db migrate`) rather than just the last part (`migrate`).

## [0.4.0] - 2026-10-24

### Added

- `$ZUB_USER_ROOT` pseudo-variable for `command_roots` entries, naming the per-user root `$HOME/.local/<name>`. It is exported to every subcommand as `ZUB_USER_ROOT` (whether or not the directory exists), so scripts can keep per-user data at `$ZUB_USER_ROOT/share`. When `$HOME` is unset, entries using it are dropped and the variable is removed from the environment.

### Changed

- **The default `command_roots` now includes a per-user layer** between the program and the project:

  ```yaml
  command_roots:
    - $ZUB_ROOT/libexec
    - $ZUB_USER_ROOT/libexec    # new: ~/.local/<name>/libexec
    - $ZUB_LOCAL_ROOT/libexec
  ```

  Commands in `~/.local/<name>/libexec` now load everywhere, overriding the program's own commands of the same name; project-local commands still override both. User commands are not marked `(local)`, and `new` still creates commands in `$ZUB_ROOT/libexec`. Programs with an explicit `command_roots` are unaffected.

## [0.3.0] - 2026-08-30

### Added

- `$ZUB_LOCAL_ROOT` pseudo-variable for `command_roots` entries: the local counterpart of `$ZUB_ROOT`, naming the `.<name>` directory that holds a project's own `libexec`/`share`. It is found by walking up from the current directory (the current directory included, searching up to `/`) to the first ancestor that has one, the way `git` finds `.git`. A project's `.<name>/libexec` now supplies its commands anywhere inside that project instead of only in the one directory containing it.
- `ZUB_LOCAL_ROOT` is exported to every subcommand when the walk found a `.<name>` directory, so scripts can reach project-local data at `$ZUB_LOCAL_ROOT/share`. It is explicitly *removed* from the environment when nothing was found, so a subcommand that re-enters `zub` from another directory can't inherit a stale value.

### Changed

- **The default `command_roots` now uses `$ZUB_LOCAL_ROOT`** rather than `$PWD`:

  ```yaml
  command_roots:
    - $ZUB_ROOT/libexec
    - $ZUB_LOCAL_ROOT/libexec   # was $PWD/.$ZUB_INSTANCE/libexec
  ```

  A `.<name>/libexec` *above* your current directory now contributes commands where it previously did not. Programs that want the old exact-match behavior should set `command_roots` explicitly with `$PWD/.$ZUB_INSTANCE/libexec`; `$PWD` keeps its literal meaning.

  Two consequences worth knowing:

  - The search looks only for `.<name>` itself and stops at the first one it finds, so a nearer `.<name>/` shadows a further one even when it holds no `libexec` — in that case no local commands load.
  - The walk continues to the filesystem root, so a `~/.<name>/` acts as a user-level overlay everywhere under your home directory.

- A command root is flagged working-directory-local (its commands marked `(local)` in listings) when its template references `$PWD` **or** `$ZUB_LOCAL_ROOT`.

[0.6.0]: https://github.com/jgdavey/zub/compare/v0.5.0...v0.6.0
[0.5.0]: https://github.com/jgdavey/zub/compare/v0.4.0...v0.5.0
[0.4.0]: https://github.com/jgdavey/zub/compare/v0.3.0...v0.4.0
[0.3.0]: https://github.com/jgdavey/zub/compare/v0.2.1...v0.3.0
