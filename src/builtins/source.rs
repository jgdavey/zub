use crate::builtins::Context;
use crate::index::{Resolution, exec_or_report};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;

/// The first executable `cmd` on `PATH`, if any.
fn which(cmd: &str) -> Option<String> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|d| d.join(cmd))
        .find(|p| {
            p.metadata()
                .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        })
        .map(|p| p.to_string_lossy().into_owned())
}

/// The command that shows `file`, and a description of it for error messages.
/// `bat` (found on `PATH`) wins: it highlights the source and pages through
/// `$BAT_PAGER`/`$PAGER` itself, so the user's pager is still honored. Next is
/// `$PAGER`, which is a shell command line (`less -R`), not a program name, so
/// it runs via `sh -c` the way git runs pagers; the file is passed as `"$@"`,
/// never spliced into the command string. Otherwise, `cat`.
fn viewer(file: &Path, bat: Option<String>, pager: Option<String>) -> (Command, String) {
    if let Some(bat) = bat {
        let mut cmd = Command::new(&bat);
        cmd.arg(file);
        return (cmd, bat);
    }
    if let Some(pager) = pager.filter(|p| !p.trim().is_empty()) {
        let mut cmd = Command::new("/bin/sh");
        cmd.arg("-c")
            .arg(format!("{pager} \"$@\""))
            .arg("sh")
            .arg(file);
        return (cmd, pager);
    }
    let mut cmd = Command::new("cat");
    cmd.arg(file);
    (cmd, "cat".to_string())
}

pub fn complete(args: &[String], ctx: &Context) -> i32 {
    // Built-ins have no source, so they are excluded from completion.
    super::complete_command_names(args, ctx, false)
}

pub fn run(args: &[String], ctx: &Context) -> i32 {
    let prog = &ctx.identity.name;
    if args.is_empty() {
        eprintln!("{prog}: please provide a command name");
        return crate::exit_codes::USAGE;
    }
    let command = args.join(" ");
    let info = match ctx.index.resolve(args) {
        Resolution::Builtin(_) => {
            eprintln!("{prog}: cannot show source of built-in `{command}'");
            return crate::exit_codes::FAILURE;
        }
        Resolution::Namespace { .. } => {
            eprintln!("{prog}: cannot show source of namespace `{command}'");
            return crate::exit_codes::FAILURE;
        }
        Resolution::NotFound => return super::report_not_found(ctx, args),
        Resolution::Command { command, .. } => command,
    };

    let (cmd, what) = viewer(&info.path, which("bat"), std::env::var("PAGER").ok());
    exec_or_report(cmd, ctx.identity, &what)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsStr;

    fn shape(cmd: &Command) -> (String, Vec<String>) {
        (
            cmd.get_program().to_string_lossy().into_owned(),
            cmd.get_args()
                .map(|a| a.to_string_lossy().into_owned())
                .collect(),
        )
    }

    const FILE: &str = "/libexec/my cmd";

    #[test]
    fn bat_wins_and_gets_the_file() {
        let (cmd, what) = viewer(
            Path::new(FILE),
            Some("/bin/bat".into()),
            Some("less -R".into()),
        );
        assert_eq!(shape(&cmd), ("/bin/bat".into(), vec![FILE.into()]));
        assert_eq!(what, "/bin/bat");
    }

    #[test]
    fn pager_with_arguments_runs_through_the_shell() {
        let (cmd, what) = viewer(Path::new(FILE), None, Some("less -R".into()));
        let (program, args) = shape(&cmd);
        assert_eq!(program, "/bin/sh");
        // The file is a separate positional arg, never part of the script.
        assert_eq!(args, vec!["-c", "less -R \"$@\"", "sh", FILE]);
        assert_eq!(cmd.get_args().last(), Some(OsStr::new(FILE)));
        assert_eq!(what, "less -R");
    }

    #[test]
    fn blank_pager_falls_back_to_cat() {
        for pager in [None, Some(String::new()), Some("  ".into())] {
            let (cmd, what) = viewer(Path::new(FILE), None, pager);
            assert_eq!(shape(&cmd), ("cat".into(), vec![FILE.into()]));
            assert_eq!(what, "cat");
        }
    }
}
