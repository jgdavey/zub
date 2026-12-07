use crate::identity::Identity;
use crate::index::{Index, Resolution};

pub mod commands;
pub mod completions;
pub mod help;
pub mod init;
pub mod new;
pub mod source;

/// Documentation and entry point for a built-in command.
#[allow(unpredictable_function_pointer_comparisons)]
#[derive(Debug, PartialEq)]
pub struct Builtin {
    pub name: &'static str,
    pub summary: &'static str,
    pub usage: &'static str,
    pub help: &'static str,
    pub run: fn(&[String], &Context) -> i32,
    pub complete: fn(&[String], &Context) -> i32,
}

pub const BUILTINS: &[Builtin] = &[
    Builtin {
        name: "commands",
        usage: "$0 [--eval | --no-eval]",
        summary: "List all commands",
        help: "Lists every command, one per line; nested commands by their full \
               name (`db migrate`). `--eval`/`--no-eval` restrict to (or exclude) \
               commands whose front-matter sets `eval: true`.",
        run: commands::run,
        complete: commands::complete,
    },
    Builtin {
        name: "completions",
        usage: "$0 <command> [args...]",
        summary: "Drive subcommand completion",
        help: "Called by the shell completion scripts.",
        run: completions::run,
        complete: completions::complete,
    },
    Builtin {
        name: "help",
        usage: "$0 [<command>]",
        summary: "Show help for a command",
        help: "Run `$0 <command>` for details.",
        run: help::run,
        complete: help::complete,
    },
    Builtin {
        name: "init",
        usage: "$0 [- [bash | zsh]]",
        summary: "Print shell integration",
        help: "Without arguments, prints setup instructions. With `-`, prints the \
               shell integration for the named shell (default: the one in \
               `$SHELL`); add `eval \"$($0 - zsh)\"` to your shell profile.",
        run: init::run,
        complete: init::complete,
    },
    Builtin {
        name: "new",
        usage: "$0 [--local] [--eval] <command>...",
        summary: "Generate a new command",
        help: "Creates a script with front-matter in the program's command root. \
               A nested name may be given as words (`db migrate`) or a path \
               (`db/migrate`). `--local` creates it in the project-local root \
               instead (the nearest `.<name>/libexec`, else one in the current \
               directory).",
        run: new::run,
        complete: new::complete,
    },
    Builtin {
        name: "source",
        usage: "$0 <command>",
        summary: "Print a command's source",
        help: "Pages the file with bat/$PAGER/cat.",
        run: source::run,
        complete: source::complete,
    },
];

/// Shared context handed to every built-in.
pub struct Context<'a> {
    pub identity: &'a Identity,
    pub index: &'a Index,
}

pub fn get(name: &str) -> Option<&'static Builtin> {
    BUILTINS.iter().find(|d| d.name == name)
}

// This is only called by dispatch, which will have already determined
// a real builtin
pub fn run(name: &str, args: &[String], ctx: &Context) -> i32 {
    match get(name) {
        Some(doc) => (doc.run)(args, ctx),
        None => unreachable!(),
    }
}

// This is only called by dispatch, which will have already determined
// a real builtin
pub fn complete(name: &str, args: &[String], ctx: &Context) -> i32 {
    match get(name) {
        Some(doc) => (doc.complete)(args, ctx),
        None => unreachable!(),
    }
}

/// Report an unknown command to stderr in the standard form — appended with a
/// "did you mean?" hint when a close match exists — and return the not-found
/// exit code. Shared by `main`'s dispatch and the `help`/`source` built-ins so
/// the wording and suggestion behavior stay identical across all three.
pub fn report_not_found(ctx: &Context, args: &[String]) -> i32 {
    eprintln!(
        "{}: no such command `{}'",
        ctx.identity.name,
        args.join(" ")
    );
    if let Some(suggestion) = ctx.index.suggest(args) {
        eprintln!("\nDid you mean `{suggestion}'?");
    }
    crate::exit_codes::NOT_FOUND
}

/// The command-name completions shared by the `help` and `source` built-ins:
/// the lines to print (one completion per line) and the exit code. With no
/// tokens it lists the top-level names (built-ins included only when
/// `include_builtins`); for a namespace it lists the children; a resolved
/// leaf/built-in offers nothing (exit 0), and unknown tokens offer nothing
/// (exit 1, so the shell falls back).
fn command_name_completions(
    args: &[String],
    index: &Index,
    include_builtins: bool,
) -> (Vec<String>, i32) {
    match index.resolve(args) {
        Resolution::NotFound if args.is_empty() => {
            let names = if include_builtins {
                index.top_level()
            } else {
                index.top_level_command_names()
            };
            (names, 0)
        }
        Resolution::NotFound => (Vec::new(), 1),
        Resolution::Namespace { namespace } => (namespace.subcommands(), 0),
        Resolution::Builtin(_) | Resolution::Command { .. } => (Vec::new(), 0),
    }
}

/// Print the command-name completions for `help`/`source`, one per line, and
/// return the exit code.
pub(crate) fn complete_command_names(
    args: &[String],
    ctx: &Context,
    include_builtins: bool,
) -> i32 {
    let (lines, code) = command_name_completions(args, ctx.index, include_builtins);
    for line in lines {
        println!("{line}");
    }
    code
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::index::index_of;

    #[test]
    fn namespace_completion_lists_children_one_per_line() {
        let index = index_of(&["db migrate", "db seed"]);
        let (lines, code) = command_name_completions(&["db".to_string()], &index, true);
        assert_eq!(lines, vec!["migrate", "seed"]);
        assert_eq!(code, 0);
    }

    #[test]
    fn empty_lists_top_level_with_builtins() {
        let index = index_of(&["who"]);
        let (lines, code) = command_name_completions(&[], &index, true);
        assert_eq!(code, 0);
        assert!(lines.contains(&"who".to_string()));
        assert!(lines.contains(&"help".to_string())); // a built-in
    }

    #[test]
    fn empty_excludes_builtins_when_flagged() {
        let index = index_of(&["who"]);
        let (lines, _) = command_name_completions(&[], &index, false);
        assert!(lines.contains(&"who".to_string()));
        assert!(!lines.contains(&"help".to_string()));
    }

    #[test]
    fn unknown_tokens_offer_nothing_with_error_code() {
        let index = index_of(&["who"]);
        let (lines, code) = command_name_completions(&["nope".to_string()], &index, true);
        assert!(lines.is_empty());
        assert_eq!(code, 1);
    }

    #[test]
    fn resolved_leaf_offers_nothing() {
        let index = index_of(&["who"]);
        let (lines, code) = command_name_completions(&["who".to_string()], &index, true);
        assert!(lines.is_empty());
        assert_eq!(code, 0);
    }
}
