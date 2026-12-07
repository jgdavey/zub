# Roadmap

Open improvement opportunities, grouped by who they affect. Items marked
**(bug)** are defects; the rest are enhancements or cleanups.

## End-user experience

### Shell integration (`init`, completion templates)

- [x] **(bug)** `source` runs `$PAGER` as a single program name, so a value with
      arguments (`PAGER="less -R"`) fails to exec. Split it like a shell would
      (or run it via `sh -c`). Also let an explicit `$PAGER` take priority over
      `bat` instead of the other way round. (`builtins/source.rs`)
      (Fixed via `sh -c`. `bat` stays first: it pages through `$PAGER` itself,
      and flipping the order would turn off highlighting for most `bat` users,
      who usually have `PAGER` set.)
- [x] **(bug)** The zsh wrapper is `{prog}() { _{prog}_wrapper $@ }`; unquoted
      `$@` drops empty arguments in zsh. Use `"$@"`. (`builtins/init.rs`)
- [x] **(bug)** `fpath=($fpath {root}/completions)` breaks when the program root
      contains spaces; quote it. Also check how the config path is put inside
      double quotes in the wrapper, since a `$` or `"` in the path would break
      it. (`builtins/init.rs`)
- [ ] bash defines the program as an `alias`, which doesn't work in scripts or
      non-interactive shells. Define a function instead.
- [ ] `export PATH=...` appends again each time the init script is sourced, so
      nested shells get duplicate entries. Skip it when the entry is already
      present.
- [ ] **(bug)** Completion candidates and summaries aren't escaped:
  - zsh `_values` treats `:` and `]` in a summary as syntax.
  - bash strips everything after `[` with `sed`, cutting candidates that
    contain `[`.
  - bash `compgen -W` splits candidates on whitespace.

  (`src/templates/completion-*.zsh`, `src/templates/completion.bash`,
  `builtins/completions.rs`)
- [ ] The eval wrapper's list of eval commands is fixed when `init` runs, so an
      eval command added later, or one from a user or project-local root (which
      changes with the current directory), isn't eval'd until the shell re-runs
      `init`. Have the wrapper check at run time instead (e.g. a cheap "is this
      an eval command?" query to `zub`).

### Diagnostics and feedback

- [ ] Unknown `zub.yml` keys are silently ignored, so a typo like
      `command_root:` quietly falls back to the defaults. Reject them
      (`#[serde(deny_unknown_fields)]`) or at least warn. (`config.rs`)
- [ ] A malformed front-matter warning prints on *every* invocation, for every
      broken command, even when running an unrelated command. Limit it to
      `help`/`commands`, or to the command being run (falls out naturally from
      lazy metadata, below).
- [ ] Add a diagnostics command (`<name> doctor`, or `commands --verbose`) that
      shows the resolved command roots, which root each command came from, and
      which commands are hidden by a higher-precedence root.
- [ ] Commands that share a built-in's name but lack `override: true` can never
      be run, yet `commands` still lists them. Warn about or flag these.

### Polish

- [ ] Hide plumbing built-ins from `help` listings: `completions` exists only
      for the completion scripts. Add a `hidden` flag to `Builtin`.
- [x] The scaffold's placeholder description shows up in `help` as
      `rush - your description`. Leave `description` out, or comment it out,
      in the generated `zub.yml`.
- [x] `new` templates hardcode `usage: <program> <command>`; use `$0` so
      renaming or moving the command keeps it correct. Reconsider the
      `(please add docs here)` placeholder summary.
- [ ] `new` could open `$EDITOR` on the file it creates (perhaps behind a
      flag).
- [ ] Expand `~` in a configured `root` (relative roots are already resolved
      against the config file's directory).
- [ ] Static completion candidates declared in front-matter (carried over
      from the README's roadmap).

### README

- [x] The release `curl` URL points to `jgdavey/sub` and mixes
      `download/latest/` with a versioned file name.
- [x] It suggests calling sibling commands directly via `$ZUB_ROOT/libexec`,
      which skips user and project-local overrides. Recommend re-entering
      through `zub` (`$ZUB_CONFIG` is set for this).
- [x] The examples still mention `rbenv`.
- [x] It documents `init - bash`, but `init`'s usage line only shows `[-]`.
- [x] Broken "Make your own program" cross-reference; leftover "make sure to
      correct the name!" note from the old source-templating era.
- [x] The zsh setup appended `init` to `~/.zshenv`, which runs before
      `compinit`, so the `compdef` call fails; use `~/.zshrc` (as `init`'s own
      instructions already say).
- [x] Move the README's Roadmap section here, or point it here.

## Codebase

- [ ] **Lazy command metadata.** `index::discover` opens and parses every
      command's header on every invocation. Dispatch only needs file names,
      plus the `override` flag for names that collide with built-ins. Parse
      metadata on demand (e.g. a `OnceCell` per `Command`). This makes normal
      runs cheap, fixes the warning noise above, and likely makes the README's
      "cache indexed commands" item unnecessary.
- [x] **Stop changing the process environment.** `env_setup::apply` and
      `completions::run` call `env::set_var`, which is `unsafe` in edition 2024
      and blocks that migration. Build an env map and pass it to each child via
      `Command::env`.
- [x] `builtins::run`/`complete` look a built-in up by name again behind an
      `unreachable!()`. Dispatch already holds the `&Builtin`; call through it.
- [x] `Resolution::components()` clones a `Vec` on every call; return a slice.
      (Removed instead: a built-in has no `String` components to borrow, and
      the only caller was `full_name()`, which now reads each variant directly.)
- [ ] `FrontMatter::interpreter` is parsed but never used ("reserved for future
      use"). Use it or remove it.
- [ ] `help` measures name width in bytes (`n.len()`) but truncates by
      characters, so non-ASCII command names misalign.
- [x] Stale docs:
  - `CLAUDE.md` describes `Resolution::Command { command, consumed }` and a
    `front` field on `Command`; the code has no `consumed` and uses
    `meta: CommandMeta`.
  - The `Config::command_roots` doc comment in `config.rs` lists the pre-0.3
    default roots.

### CI and tests

- [ ] Run `scripts/test_migrate_frontmatter.py` in CI.
- [ ] Lint `src/templates/` with `shellcheck`.
- [ ] Add end-to-end tests that source the generated `init` and completion
      scripts in real bash and zsh. Most of the shell-integration bugs above
      live in this untested layer.
- [x] Declare a minimum supported Rust version (`rust-version`) in
      `Cargo.toml`: 1.88, set by let-chains (dependencies need at most 1.85).
- [x] Check the declared `rust-version` in CI by building and testing with
      that toolchain, so a newer language feature or dependency can't raise
      it unnoticed.
