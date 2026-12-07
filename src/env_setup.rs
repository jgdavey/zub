use crate::identity::Identity;
use std::process::Command;

pub const CONFIG: &str = "ZUB_CONFIG";
pub const INSTANCE: &str = "ZUB_INSTANCE";
pub const ROOT: &str = "ZUB_ROOT";
pub const LOCAL_ROOT: &str = "ZUB_LOCAL_ROOT";
pub const USER_ROOT: &str = "ZUB_USER_ROOT";

/// Give `cmd` the program's identity in its environment, so every child process
/// zub starts (a subcommand, its `--help`/`--complete`, a pager) inherits it.
/// The variables are set on the child, never on zub's own process environment:
/// mutating that is `unsafe` from edition 2024 on, and keeping it untouched
/// leaves this a pure function of `id`.
///
/// We deliberately do *not* add libexec to `PATH`: subcommands are reachable
/// only through `zub` (or the generated wrapper), never as standalone
/// executables on `PATH`, so they can't shadow built-ins, system commands, or
/// each other. A subcommand that needs a sibling re-enters via `zub` —
/// `ZUB_CONFIG` is set for exactly that.
pub fn apply<'c>(id: &Identity, cmd: &'c mut Command) -> &'c mut Command {
    cmd.env(CONFIG, &id.config_path)
        .env(ROOT, &id.root)
        .env(INSTANCE, &id.name);
    // Removed rather than left alone when unresolved: otherwise a subcommand
    // re-entering `zub` from a different directory (or environment) would
    // inherit a stale value from the outer invocation.
    for (var, dir) in [(LOCAL_ROOT, &id.local_root), (USER_ROOT, &id.user_root)] {
        match dir {
            Some(dir) => cmd.env(var, dir),
            None => cmd.env_remove(var),
        };
    }
    cmd
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::identity::fixture;
    use std::collections::BTreeMap;
    use std::ffi::{OsStr, OsString};
    use std::path::PathBuf;

    /// The explicit env changes `apply` makes: `Some(value)` for a set,
    /// `None` for a removal.
    fn changes(id: &Identity) -> BTreeMap<OsString, Option<OsString>> {
        let mut cmd = Command::new("true");
        apply(id, &mut cmd);
        cmd.get_envs()
            .map(|(k, v)| (k.to_owned(), v.map(OsStr::to_owned)))
            .collect()
    }

    #[test]
    fn sets_identity_vars_on_the_child() {
        let id = fixture("rush", "/opt/rush");
        let env = changes(&id);
        assert_eq!(env[OsStr::new(CONFIG)], Some("/opt/rush/zub.yml".into()));
        assert_eq!(env[OsStr::new(ROOT)], Some("/opt/rush".into()));
        assert_eq!(env[OsStr::new(INSTANCE)], Some("rush".into()));
    }

    #[test]
    fn removes_unresolved_local_and_user_roots() {
        let id = fixture("rush", "/opt/rush");
        let env = changes(&id);
        assert_eq!(env[OsStr::new(LOCAL_ROOT)], None);
        assert_eq!(env[OsStr::new(USER_ROOT)], None);
    }

    #[test]
    fn sets_resolved_local_and_user_roots() {
        let mut id = fixture("rush", "/opt/rush");
        id.local_root = Some(PathBuf::from("/work/.rush"));
        id.user_root = Some(PathBuf::from("/home/me/.local/rush"));
        let env = changes(&id);
        assert_eq!(env[OsStr::new(LOCAL_ROOT)], Some("/work/.rush".into()));
        assert_eq!(
            env[OsStr::new(USER_ROOT)],
            Some("/home/me/.local/rush".into())
        );
    }
}
