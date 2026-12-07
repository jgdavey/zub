use crate::builtins::Context;
use lexopt::prelude::*;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;

pub struct Options {
    pub local: bool,
    pub eval: bool,
    /// The positional name words, as given (`db migrate` or `db/migrate`).
    pub command: Vec<String>,
}

/// Parse `new`'s flags: `-l`/`--local`, `--eval`, and the positional command
/// name, which may span several words (`db migrate`) — use `--` before a name
/// that starts with a dash.
pub fn parse_flags(args: &[String]) -> Result<Options, lexopt::Error> {
    let mut opts = Options {
        local: false,
        eval: false,
        command: Vec::new(),
    };
    let mut parser = lexopt::Parser::from_args(args.iter().cloned());
    while let Some(arg) = parser.next()? {
        match arg {
            Short('l') | Long("local") => opts.local = true,
            Long("eval") => opts.eval = true,
            Value(val) => opts.command.push(val.string()?),
            _ => return Err(arg.unexpected()),
        }
    }
    Ok(opts)
}

/// Split the positional name words into command components, accepting both
/// `db migrate` and `db/migrate`. Rejects anything that would land outside the
/// command root or that discovery would never index: an empty component (from
/// a leading, trailing, or doubled `/`, i.e. an absolute path), and a
/// component starting with `.` (`..` escapes the root; dotfiles are skipped).
pub fn command_components(words: &[String]) -> Result<Vec<String>, String> {
    let components: Vec<String> = words
        .iter()
        .flat_map(|w| w.split('/'))
        .map(String::from)
        .collect();
    if components.is_empty() {
        return Err("please provide a command name to generate".to_string());
    }
    let name = words.join(" ");
    for component in &components {
        if component.is_empty() {
            return Err(format!("invalid command name `{name}': empty name part"));
        }
        if component == "." || component == ".." {
            return Err(format!(
                "invalid command name `{name}': `{component}' is not allowed"
            ));
        }
        if component.starts_with('.') {
            return Err(format!(
                "invalid command name `{name}': `{component}' may not start with `.'"
            ));
        }
        if component.chars().any(char::is_whitespace) {
            return Err(format!(
                "invalid command name `{name}': `{component}' contains whitespace"
            ));
        }
    }
    Ok(components)
}

/// The script body for a new subcommand. `usage` is `$0`, which zub expands
/// to the full command name, so it stays right if the file is renamed or
/// moved. `summary` and `help` are commented-out YAML inside the front-matter
/// block: they show the format without a placeholder leaking into `help` (an
/// undocumented command lists as `(no summary)` until one is written).
pub fn command_template(program: &str, command: &str) -> String {
    format!(
        "#!/usr/bin/env bash\n\
         #@ usage: $0\n\
         #@ # summary: One line, shown in the `{program} help` command list\n\
         #@ # help: |\n\
         #@ #   Longer help, shown by `{program} help {command}`. It can span\n\
         #@ #   several lines and include examples.\n\
         set -euo pipefail\n\
         \n\
         echo \"TODO: implement {program} {command}\"\n"
    )
}

/// The script body for a new eval command (`eval: true`). Its stdout is `eval`'d
/// by the shell, so the stub emits a shell statement rather than running work.
/// Documented like [`command_template`].
pub fn eval_template(program: &str, command: &str) -> String {
    format!(
        "#!/usr/bin/env bash\n\
         #@ usage: $0\n\
         #@ eval: true\n\
         #@ # summary: One line, shown in the `{program} help` command list\n\
         set -euo pipefail\n\
         \n\
         # The shell integration from `{program} init` evals this command's\n\
         # stdout, so `{program} {command}` can change the calling shell.\n\
         echo 'cd /some/path'\n"
    )
}

pub fn complete(_args: &[String], _ctx: &Context) -> i32 {
    println!("--local");
    println!("--eval");
    0
}

pub fn run(args: &[String], ctx: &Context) -> i32 {
    let opts = match parse_flags(args) {
        Ok(opts) => opts,
        Err(e) => {
            eprintln!("{}: {e}", ctx.identity.name);
            return crate::exit_codes::USAGE;
        }
    };
    let program = &ctx.identity.name;
    let components = match command_components(&opts.command) {
        Ok(components) => components,
        Err(msg) => {
            eprintln!("{program}: {msg}");
            return crate::exit_codes::USAGE;
        }
    };

    // A `--local` command goes in the highest-precedence local command root
    // (by default the nearest `.<name>/libexec`, else `<cwd>/.<name>/libexec`);
    // otherwise it goes in the program's primary (non-local) command root.
    let libexec: PathBuf = if opts.local {
        match &ctx.identity.local_command_dir {
            Some(dir) => dir.clone(),
            None => {
                eprintln!("{program}: no local command root is configured in command_roots");
                return crate::exit_codes::FAILURE;
            }
        }
    } else {
        ctx.identity.new_command_dir()
    };
    // Each name part nests the file one level; the displayed (space-joined)
    // name is what the user types: `new db migrate` (or `db/migrate`) ->
    // `libexec/db/migrate`, invoked as `<program> db migrate`.
    let filepath = components.iter().fold(libexec.clone(), |p, c| p.join(c));
    let display = components.join(" ");

    if filepath.exists() {
        eprintln!("{program}: command already exists: {}", filepath.display());
        return crate::exit_codes::FAILURE;
    }
    let parent = filepath.parent().unwrap_or(&libexec);
    if let Err(e) = fs::create_dir_all(parent) {
        eprintln!("{program}: could not create {}: {e}", parent.display());
        return crate::exit_codes::FAILURE;
    }
    let body = if opts.eval {
        eval_template(program, &display)
    } else {
        command_template(program, &display)
    };
    if let Err(e) = fs::write(&filepath, body) {
        eprintln!("{program}: could not write {}: {e}", filepath.display());
        return crate::exit_codes::FAILURE;
    }
    let _ = fs::set_permissions(&filepath, fs::Permissions::from_mode(0o755));

    println!("Generated {}", filepath.display());
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::identity::{CommandRoot, fixture};
    use crate::index::Index;
    use std::path::Path;
    use tempfile::tempdir;

    fn run_in(root: &Path, args: &[&str]) {
        let id = fixture("rush", root);
        let index = Index::default();
        let ctx = Context {
            identity: &id,
            index: &index,
        };
        let owned: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        run(&owned, &ctx);
    }

    #[test]
    fn run_writes_bare_executable_command_file() {
        let root = tempdir().unwrap();
        run_in(root.path(), &["greet"]);
        let path = root.path().join("libexec").join("greet");
        let body = fs::read_to_string(&path).unwrap();
        assert!(body.contains("#@ usage: $0\n"));
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o111,
            0o111
        );
    }

    #[test]
    fn run_writes_into_primary_command_root() {
        let root = tempdir().unwrap();
        let mut id = fixture("rush", root.path());
        // Commands are created in the primary (first non-local) root.
        id.command_roots = vec![CommandRoot {
            path: root.path().join("cmds"),
            is_local: false,
        }];
        let index = Index::default();
        let ctx = Context {
            identity: &id,
            index: &index,
        };
        run(&["greet".to_string()], &ctx);
        assert!(root.path().join("cmds").join("greet").exists());
        assert!(!root.path().join("libexec").join("greet").exists());
    }

    #[test]
    fn run_nested_creates_dirs_and_space_joined_name() {
        let root = tempdir().unwrap();
        run_in(root.path(), &["db/migrate"]);
        let path = root.path().join("libexec").join("db").join("migrate");
        let body = fs::read_to_string(&path).unwrap();
        assert!(body.contains("`rush help db migrate`"));
        assert!(body.contains("TODO: implement rush db migrate"));
    }

    #[test]
    fn template_parses_with_usage_only_and_no_placeholder_docs() {
        let t = command_template("rush", "who");
        assert!(t.starts_with("#!/usr/bin/env bash\n"));
        // The commented-out keys are visible to the author...
        assert!(t.contains("#@ # summary:"));
        assert!(t.contains("#@ # help: |"));
        // ...but parse to nothing, so no placeholder reaches `help`.
        let meta = crate::command_meta::try_parse_command_str(&t).unwrap();
        assert_eq!(meta.usage().as_deref(), Some("$0"));
        assert_eq!(meta.summary(), None);
        assert_eq!(meta.help(), None);
    }

    #[test]
    fn parse_flags_reads_local_and_eval() {
        let opts = parse_flags(&[
            "--local".to_string(),
            "--eval".to_string(),
            "greet".to_string(),
        ])
        .unwrap();
        assert!(opts.local);
        assert!(opts.eval);
        assert_eq!(opts.command, vec!["greet"]);
    }

    #[test]
    fn eval_template_declares_eval_and_emits_stub() {
        let t = eval_template("rush", "cd");
        assert!(t.contains("echo 'cd /some/path'"));
        let meta = crate::command_meta::try_parse_command_str(&t).unwrap();
        assert!(meta.eval());
        assert_eq!(meta.usage().as_deref(), Some("$0"));
        assert_eq!(meta.summary(), None);
    }

    #[test]
    fn parse_flags_requires_command() {
        let opts = parse_flags(&["--local".to_string()]).unwrap();
        assert!(opts.command.is_empty());
        assert!(command_components(&opts.command).is_err());
    }

    fn words(ws: &[&str]) -> Vec<String> {
        ws.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn command_components_accepts_words_and_slashes() {
        let expected = vec!["db".to_string(), "migrate".to_string()];
        assert_eq!(
            command_components(&words(&["db", "migrate"])),
            Ok(expected.clone())
        );
        assert_eq!(command_components(&words(&["db/migrate"])), Ok(expected));
    }

    #[test]
    fn command_components_rejects_escapes_and_undiscoverable_names() {
        for bad in [
            &["../../escaped"][..],
            &["/etc/passwd"],
            &["db/"],
            &["db//migrate"],
            &[".hidden"],
            &["db", ".."],
            &[""],
            &["two words"],
        ] {
            assert!(command_components(&words(bad)).is_err(), "accepted {bad:?}");
        }
    }

    #[test]
    fn run_rejects_name_escaping_the_command_root() {
        let root = tempdir().unwrap();
        let libexec = root.path().join("libexec");
        fs::create_dir(&libexec).unwrap();
        run_in(root.path(), &["../escaped"]);
        assert!(!root.path().join("escaped").exists());
    }

    #[test]
    fn run_local_writes_into_local_command_dir() {
        let root = tempdir().unwrap();
        let mut id = fixture("rush", root.path());
        let local = root.path().join("proj/.rush/libexec");
        id.local_command_dir = Some(local.clone());
        let index = Index::default();
        let ctx = Context {
            identity: &id,
            index: &index,
        };
        let code = run(&words(&["--local", "greet"]), &ctx);
        assert_eq!(code, 0);
        assert!(local.join("greet").exists());
    }

    #[test]
    fn run_local_fails_without_local_command_dir() {
        let root = tempdir().unwrap();
        let id = fixture("rush", root.path());
        let index = Index::default();
        let ctx = Context {
            identity: &id,
            index: &index,
        };
        let code = run(&words(&["--local", "greet"]), &ctx);
        assert_eq!(code, crate::exit_codes::FAILURE);
    }
}
