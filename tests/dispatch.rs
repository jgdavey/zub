use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;
use tempfile::tempdir;

/// Write an executable command at `<root>/libexec/<rel>` (rel may be nested).
fn write_cmd(root: &Path, rel: &str, body: &str) {
    let path = root.join("libexec").join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, body).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
}

/// Build a temp program tree with one external command named `hi`. Returns the
/// temp dir; the config lives at `<root>/zub.yml`.
fn program_tree(name: &str) -> tempfile::TempDir {
    let dir = tempdir().unwrap();
    fs::write(dir.path().join("zub.yml"), format!("name: {name}\n")).unwrap();
    write_cmd(dir.path(), "hi", "#!/bin/sh\necho hello-from-hi\n");
    dir
}

fn config_path(root: &Path) -> std::path::PathBuf {
    root.join("zub.yml")
}

#[test]
fn dispatches_external_command_via_flag() {
    let tree = program_tree("rush");
    let bin = env!("CARGO_BIN_EXE_zub");
    let out = Command::new(bin)
        .arg("-C")
        .arg(config_path(tree.path()))
        .arg("hi")
        .output()
        .unwrap();
    assert!(out.status.success());
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "hello-from-hi");
}

#[test]
fn dispatches_external_command_via_env() {
    let tree = program_tree("rush");
    let bin = env!("CARGO_BIN_EXE_zub");
    let out = Command::new(bin)
        .env("ZUB_CONFIG", config_path(tree.path()))
        .arg("hi")
        .output()
        .unwrap();
    assert!(out.status.success());
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "hello-from-hi");
}

#[test]
fn flag_overrides_env() {
    let tree = program_tree("rush");
    let bin = env!("CARGO_BIN_EXE_zub");
    let out = Command::new(bin)
        .env("ZUB_CONFIG", "/nonexistent/zub.yml")
        .arg("-C")
        .arg(config_path(tree.path()))
        .arg("hi")
        .output()
        .unwrap();
    assert!(out.status.success());
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "hello-from-hi");
}

#[test]
fn missing_config_errors() {
    let bin = env!("CARGO_BIN_EXE_zub");
    let out = Command::new(bin)
        .arg("hi")
        .env_remove("ZUB_CONFIG")
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("no config"));
}

#[test]
fn version_flag_prints_version_without_config() {
    let bin = env!("CARGO_BIN_EXE_zub");
    for flag in ["-V", "--version"] {
        let out = Command::new(bin)
            .arg(flag)
            .env_remove("ZUB_CONFIG") // no config needed for --version
            .output()
            .unwrap();
        assert!(out.status.success(), "{flag} should exit 0");
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(stdout.contains("zub"), "{flag} got: {stdout}");
        assert!(
            stdout.contains(env!("CARGO_PKG_VERSION")),
            "{flag} got: {stdout}"
        );
    }
}

#[test]
fn config_flag_without_value_errors() {
    let bin = env!("CARGO_BIN_EXE_zub");
    let out = Command::new(bin)
        .arg("--config")
        .env_remove("ZUB_CONFIG")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("missing argument"), "got: {stderr}");
    assert!(stderr.contains("config"), "got: {stderr}");
}

#[test]
fn dispatches_nested_command_and_passes_remaining_args() {
    let tree = program_tree("rush");
    write_cmd(
        tree.path(),
        "db/migrate",
        "#!/bin/sh\necho \"migrate got: $*\"\n",
    );
    let bin = env!("CARGO_BIN_EXE_zub");
    let out = Command::new(bin)
        .arg("-C")
        .arg(config_path(tree.path()))
        .args(["db", "migrate", "--force"])
        .output()
        .unwrap();
    assert!(out.status.success());
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim(),
        "migrate got: --force"
    );
}

#[test]
fn dynamic_help_appends_script_help_output() {
    let tree = program_tree("rush");
    // The command prints its own help when invoked with --help, and declares
    // dynamic_help so `help greet` runs it after the static front-matter text.
    write_cmd(
        tree.path(),
        "greet",
        "#!/bin/sh\n\
         #@ summary: greet someone\n\
         #@ usage: rush greet <name>\n\
         #@ help: Static help line.\n\
         #@ dynamic_help: true\n\
         if [ \"$1\" = --help ]; then echo \"Dynamic help line.\"; exit 0; fi\n\
         echo \"hi $1\"\n",
    );
    let bin = env!("CARGO_BIN_EXE_zub");
    let out = Command::new(bin)
        .arg("-C")
        .arg(config_path(tree.path()))
        .args(["help", "greet"])
        .output()
        .unwrap();
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("Static help line."), "got: {stdout}");
    assert!(stdout.contains("Dynamic help line."), "got: {stdout}");
    // Static text precedes the script's own output.
    assert!(
        stdout.find("Static help line.").unwrap() < stdout.find("Dynamic help line.").unwrap(),
        "static help should come first: {stdout}"
    );
}

#[test]
fn static_help_does_not_run_script() {
    let tree = program_tree("rush");
    // No dynamic_help: the script must not be invoked, only the static text shows.
    write_cmd(
        tree.path(),
        "greet",
        "#!/bin/sh\n\
         #@ summary: greet someone\n\
         #@ usage: rush greet <name>\n\
         #@ help: Static help line.\n\
         if [ \"$1\" = --help ]; then echo \"Dynamic help line.\"; exit 0; fi\n\
         echo \"hi $1\"\n",
    );
    let bin = env!("CARGO_BIN_EXE_zub");
    let out = Command::new(bin)
        .arg("-C")
        .arg(config_path(tree.path()))
        .args(["help", "greet"])
        .output()
        .unwrap();
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("Static help line."), "got: {stdout}");
    assert!(!stdout.contains("Dynamic help line."), "got: {stdout}");
}

#[test]
fn unknown_command_errors() {
    let tree = program_tree("rush");
    let bin = env!("CARGO_BIN_EXE_zub");
    let out = Command::new(bin)
        .arg("-C")
        .arg(config_path(tree.path()))
        .arg("nope")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(127)); // exit_codes::NOT_FOUND
    assert!(String::from_utf8_lossy(&out.stderr).contains("no such command `nope'"));
}

#[test]
fn help_for_undocumented_command_synthesizes_usage() {
    let tree = program_tree("rush");
    // A command with no front-matter at all.
    write_cmd(tree.path(), "bare", "#!/bin/sh\necho hi\n");
    let bin = env!("CARGO_BIN_EXE_zub");
    let out = Command::new(bin)
        .arg("-C")
        .arg(config_path(tree.path()))
        .args(["help", "bare"])
        .output()
        .unwrap();
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("Usage: rush bare [<args>]"));
}

#[test]
fn help_header_shows_version_and_description() {
    let dir = tempdir().unwrap();
    fs::write(
        dir.path().join("zub.yml"),
        "name: rush\nversion: 9.9.9\ndescription: fleet tool\n",
    )
    .unwrap();
    write_cmd(dir.path(), "hi", "#!/bin/sh\n");
    let bin = env!("CARGO_BIN_EXE_zub");
    let out = Command::new(bin)
        .arg("-C")
        .arg(config_path(dir.path()))
        .arg("help")
        .output()
        .unwrap();
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.starts_with("rush 9.9.9 - fleet tool"));
}

#[test]
fn unknown_command_suggests_a_close_match() {
    let tree = program_tree("rush");
    write_cmd(tree.path(), "status", "#!/bin/sh\n");
    let bin = env!("CARGO_BIN_EXE_zub");
    let out = Command::new(bin)
        .arg("-C")
        .arg(config_path(tree.path()))
        .arg("statsu")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(127));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("no such command `statsu'"));
    assert!(stderr.contains("Did you mean `status'?"));
}

#[test]
fn mistyped_subcommand_suggests_within_its_namespace() {
    let tree = program_tree("rush");
    write_cmd(tree.path(), "db/migrate", "#!/bin/sh\n");
    let bin = env!("CARGO_BIN_EXE_zub");
    let out = Command::new(bin)
        .arg("-C")
        .arg(config_path(tree.path()))
        .args(["db", "migrt"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(127));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("no such command `db migrt'"));
    assert!(stderr.contains("Did you mean `db migrate'?"));
}

/// Write an executable at `<root>/<dir>/<rel>`.
fn write_cmd_in(root: &Path, dir: &str, rel: &str, body: &str) {
    let path = root.join(dir).join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, body).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
}

#[test]
fn command_roots_overlay_later_root_wins() {
    // Two roots, base then overlay (lowest precedence first). `hi` is defined in
    // both — the overlay must win — and `base-only` only in the base.
    let dir = tempdir().unwrap();
    fs::write(
        dir.path().join("zub.yml"),
        "name: rush\ncommand_roots:\n  - $ZUB_ROOT/base\n  - $ZUB_ROOT/over\n",
    )
    .unwrap();
    write_cmd_in(dir.path(), "base", "hi", "#!/bin/sh\necho from-base\n");
    write_cmd_in(
        dir.path(),
        "base",
        "base-only",
        "#!/bin/sh\necho base-only\n",
    );
    write_cmd_in(dir.path(), "over", "hi", "#!/bin/sh\necho from-over\n");

    let bin = env!("CARGO_BIN_EXE_zub");
    let run = |cmd: &str| {
        let out = Command::new(bin)
            .arg("-C")
            .arg(config_path(dir.path()))
            .arg(cmd)
            .output()
            .unwrap();
        assert!(out.status.success());
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    };
    assert_eq!(run("hi"), "from-over"); // overlay wins the collision
    assert_eq!(run("base-only"), "base-only"); // base still scanned
}

// --- usage-style (`#USAGE`) commands ---

/// Whether the `usage` binary is on `PATH`. Tests that delegate to it skip
/// (rather than fail) when it is absent, so the suite stays green without it.
fn usage_available() -> bool {
    Command::new("usage")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

/// A usage-style command's `about` is read in-house (no `usage` binary needed)
/// and shown as its summary in the command listing.
#[test]
fn usage_command_summary_listed_without_usage_binary() {
    let tree = program_tree("rush");
    write_cmd(
        tree.path(),
        "greet",
        "#!/usr/bin/env -S usage bash\n\
         #USAGE about \"Greet a person\"\n\
         #USAGE arg \"<name>\"\n\
         echo \"hi $usage_name\"\n",
    );
    let bin = env!("CARGO_BIN_EXE_zub");
    let out = Command::new(bin)
        .arg("-C")
        .arg(config_path(tree.path()))
        .arg("help") // bare help prints the top-level table
        .output()
        .unwrap();
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("greet"), "got: {stdout}");
    assert!(stdout.contains("Greet a person"), "got: {stdout}");
}

/// `help <cmd>` for a usage command delegates entirely to the `usage` binary
/// (via the script's `--help`), with no static front-matter rendered by zub.
#[test]
fn usage_command_help_delegates_to_usage_binary() {
    if !usage_available() {
        eprintln!("skipping: `usage` binary not installed");
        return;
    }
    let tree = program_tree("rush");
    write_cmd(
        tree.path(),
        "greet",
        "#!/usr/bin/env -S usage bash\n\
         #USAGE about \"Greet a person\"\n\
         #USAGE flag \"-l --loud\" help=\"Shout\"\n\
         #USAGE arg \"<name>\" help=\"Who to greet\"\n\
         echo \"hi $usage_name\"\n",
    );
    let bin = env!("CARGO_BIN_EXE_zub");
    let out = Command::new(bin)
        .arg("-C")
        .arg(config_path(tree.path()))
        .args(["help", "greet"])
        .output()
        .unwrap();
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    // usage renders the full help, including the flag declared in the spec.
    assert!(stdout.contains("--loud"), "got: {stdout}");
    assert!(stdout.contains("Greet a person"), "got: {stdout}");
}

/// Completion for a usage command is delegated to `usage complete-word`, whose
/// candidates zub re-emits in its `name[summary]` format.
#[test]
fn usage_command_completion_delegates_to_usage_binary() {
    if !usage_available() {
        eprintln!("skipping: `usage` binary not installed");
        return;
    }
    let tree = program_tree("rush");
    write_cmd(
        tree.path(),
        "greet",
        "#!/usr/bin/env -S usage bash\n\
         #USAGE about \"Greet a person\"\n\
         #USAGE flag \"-l --loud\" help=\"Shout\"\n\
         #USAGE flag \"-g --greeting <greeting>\" help=\"Greeting word\"\n\
         #USAGE arg \"<name>\"\n\
         echo hi\n",
    );
    let bin = env!("CARGO_BIN_EXE_zub");
    let out = Command::new(bin)
        .arg("-C")
        .arg(config_path(tree.path()))
        .env("COMP_WORD", "--") // completing a flag
        .args(["completions", "greet"])
        .output()
        .unwrap();
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    // The flags from the spec come back, in zub's `name[summary]` format.
    assert!(stdout.contains("--loud[Shout]"), "got: {stdout}");
    assert!(
        stdout.contains("--greeting[Greeting word]"),
        "got: {stdout}"
    );
}

/// A workspace with `.<name>/libexec/<cmd>` at its top and an empty `a/b`
/// nested inside it. Returns the temp dir; run `zub` from `<dir>/a/b` to
/// exercise the upward walk.
fn workspace(name: &str, cmd: &str, body: &str) -> tempfile::TempDir {
    let dir = tempdir().unwrap();
    let libexec = dir.path().join(format!(".{name}")).join("libexec");
    fs::create_dir_all(&libexec).unwrap();
    let path = libexec.join(cmd);
    fs::write(&path, body).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    fs::create_dir_all(dir.path().join("a/b")).unwrap();
    dir
}

#[test]
fn local_command_dispatches_from_a_nested_directory() {
    let tree = program_tree("rush");
    let work = workspace("rush", "local-cmd", "#!/bin/sh\necho from-local\n");
    let bin = env!("CARGO_BIN_EXE_zub");
    let out = Command::new(bin)
        .arg("-C")
        .arg(config_path(tree.path()))
        .arg("local-cmd")
        .current_dir(work.path().join("a/b"))
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "from-local");
}

#[test]
fn source_runs_pager_with_arguments_through_the_shell() {
    // A program root with a space in it: the file path must reach the pager
    // as one argument.
    let dir = tempdir().unwrap();
    let root = dir.path().join("my prog");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("zub.yml"), "name: rush\n").unwrap();
    write_cmd(&root, "hi", "#!/bin/sh\necho hello-from-hi\n");
    // An empty PATH, so no `bat` is found and `$PAGER` is used.
    let empty_path = tempdir().unwrap();
    let bin = env!("CARGO_BIN_EXE_zub");
    let out = Command::new(bin)
        .arg("-C")
        .arg(config_path(&root))
        .args(["source", "hi"])
        .env("PATH", empty_path.path())
        .env("PAGER", "/usr/bin/sed -e s/^/X:/")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "X:#!/bin/sh\nX:echo hello-from-hi\n"
    );
}

#[test]
fn new_local_from_nested_directory_writes_into_existing_local_root() {
    let tree = program_tree("rush");
    let work = workspace("rush", "local-cmd", "#!/bin/sh\necho from-local\n");
    let nested = work.path().join("a/b");
    let bin = env!("CARGO_BIN_EXE_zub");
    let out = Command::new(bin)
        .arg("-C")
        .arg(config_path(tree.path()))
        .args(["new", "--local", "greet"])
        .current_dir(&nested)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    // Written into the project's `.rush`, not a new `a/b/.rush` that would
    // shadow it.
    assert!(work.path().join(".rush/libexec/greet").exists());
    assert!(!nested.join(".rush").exists());
    // ...so both the new and the existing local commands still dispatch.
    for cmd in ["greet", "local-cmd"] {
        let out = Command::new(bin)
            .arg("-C")
            .arg(config_path(tree.path()))
            .arg(cmd)
            .current_dir(&nested)
            .output()
            .unwrap();
        assert!(out.status.success(), "`{cmd}' failed");
    }
}

#[test]
fn relative_root_resolves_against_config_dir() {
    let tree = program_tree("rush");
    let cfg_dir = tempdir().unwrap();
    let cfg = cfg_dir.path().join("zub.yml");
    // A relative path from the config's directory to the program tree.
    let rel = Path::new("..")
        .join(cfg_dir.path().file_name().unwrap())
        .join("..")
        .join(tree.path().file_name().unwrap());
    fs::write(&cfg, format!("name: rush\nroot: {}\n", rel.display())).unwrap();
    let bin = env!("CARGO_BIN_EXE_zub");
    let out = Command::new(bin)
        .arg("-C")
        .arg(&cfg)
        .arg("hi")
        .current_dir("/")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "hello-from-hi");
}

#[test]
fn subcommand_sees_identity_and_can_reenter_zub() {
    let tree = program_tree("rush");
    let bin = env!("CARGO_BIN_EXE_zub");
    // `zub` re-entered by name, found via PATH, configured by ZUB_CONFIG alone.
    let bin_dir = Path::new(bin).parent().unwrap();
    write_cmd(
        tree.path(),
        "ident",
        "#!/bin/sh\necho \"$ZUB_INSTANCE|$ZUB_ROOT|$ZUB_CONFIG\"\nzub hi\n",
    );
    let out = Command::new(bin)
        .arg("-C")
        .arg(config_path(tree.path()))
        .arg("ident")
        .env_remove("ZUB_CONFIG")
        .env("PATH", bin_dir)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let root = tree.path().canonicalize().unwrap();
    let expected = format!(
        "rush|{}|{}\nhello-from-hi",
        root.display(),
        root.join("zub.yml").display()
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), expected);
}

#[test]
fn completion_delegate_sees_comp_vars() {
    let tree = program_tree("rush");
    write_cmd(
        tree.path(),
        "deploy",
        "#!/bin/sh\n#@ complete: true\n\
         if [ \"$1\" = --complete ]; then\n\
           echo \"last=[$COMP_LASTARG] penult=[$COMP_PENULT] root=[$ZUB_ROOT]\"\n\
           exit 0\n\
         fi\n",
    );
    let bin = env!("CARGO_BIN_EXE_zub");
    let out = Command::new(bin)
        .arg("-C")
        .arg(config_path(tree.path()))
        .args(["completions", "deploy", "--region", "us"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let root = tree.path().canonicalize().unwrap();
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim(),
        format!("last=[us] penult=[--region] root=[{}]", root.display())
    );
}

#[test]
fn subcommand_sees_zub_local_root() {
    let tree = program_tree("rush");
    let work = workspace("rush", "where", "#!/bin/sh\necho \"$ZUB_LOCAL_ROOT\"\n");
    let bin = env!("CARGO_BIN_EXE_zub");
    let out = Command::new(bin)
        .arg("-C")
        .arg(config_path(tree.path()))
        .arg("where")
        .current_dir(work.path().join("a/b"))
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        Path::new(String::from_utf8_lossy(&out.stdout).trim())
            .canonicalize()
            .unwrap(),
        work.path().join(".rush").canonicalize().unwrap()
    );
}

#[test]
fn zub_local_root_is_unset_when_no_marker_is_found() {
    let tree = program_tree("rush");
    write_cmd(
        tree.path(),
        "where",
        "#!/bin/sh\necho \"[${ZUB_LOCAL_ROOT-unset}]\"\n",
    );
    // No `.rush` anywhere above this dir, but a stale value in the environment.
    let elsewhere = tempdir().unwrap();
    let bin = env!("CARGO_BIN_EXE_zub");
    let out = Command::new(bin)
        .arg("-C")
        .arg(config_path(tree.path()))
        .arg("where")
        .env("ZUB_LOCAL_ROOT", "/stale")
        .current_dir(elsewhere.path())
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "[unset]");
}

// --- user root (`$HOME/.local/<name>`) ---

/// A fake `$HOME` holding `.local/<name>/libexec/<cmd>`.
fn user_home(name: &str, cmd: &str, body: &str) -> tempfile::TempDir {
    let home = tempdir().unwrap();
    write_cmd_in(home.path(), &format!(".local/{name}/libexec"), cmd, body);
    home
}

#[test]
fn user_command_overrides_program_command() {
    let tree = program_tree("rush"); // defines `hi`
    let home = user_home("rush", "hi", "#!/bin/sh\necho from-user\n");
    let elsewhere = tempdir().unwrap();
    let bin = env!("CARGO_BIN_EXE_zub");
    let out = Command::new(bin)
        .arg("-C")
        .arg(config_path(tree.path()))
        .arg("hi")
        .env("HOME", home.path())
        .current_dir(elsewhere.path())
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "from-user");
}

#[test]
fn local_command_overrides_user_command() {
    let tree = program_tree("rush");
    let home = user_home("rush", "hi", "#!/bin/sh\necho from-user\n");
    let work = workspace("rush", "hi", "#!/bin/sh\necho from-local\n");
    let bin = env!("CARGO_BIN_EXE_zub");
    let out = Command::new(bin)
        .arg("-C")
        .arg(config_path(tree.path()))
        .arg("hi")
        .env("HOME", home.path())
        .current_dir(work.path().join("a/b"))
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "from-local");
}

#[test]
fn subcommand_sees_zub_user_root() {
    let tree = program_tree("rush");
    write_cmd(tree.path(), "where", "#!/bin/sh\necho \"$ZUB_USER_ROOT\"\n");
    // No `.local/rush` under this HOME: the variable is still the path.
    let home = tempdir().unwrap();
    let elsewhere = tempdir().unwrap();
    let bin = env!("CARGO_BIN_EXE_zub");
    let out = Command::new(bin)
        .arg("-C")
        .arg(config_path(tree.path()))
        .arg("where")
        .env("HOME", home.path())
        .current_dir(elsewhere.path())
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim(),
        home.path().join(".local/rush").to_string_lossy()
    );
}

#[test]
fn zub_user_root_is_unset_without_home() {
    let tree = program_tree("rush");
    write_cmd(
        tree.path(),
        "where",
        "#!/bin/sh\necho \"[${ZUB_USER_ROOT-unset}]\"\n",
    );
    let elsewhere = tempdir().unwrap();
    let bin = env!("CARGO_BIN_EXE_zub");
    let out = Command::new(bin)
        .arg("-C")
        .arg(config_path(tree.path()))
        .arg("where")
        .env_remove("HOME")
        .env("ZUB_USER_ROOT", "/stale")
        .current_dir(elsewhere.path())
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "[unset]");
}

// --- init's shell integration ---

/// A program scaffolded (completion scripts included) at a root whose path has
/// a space, `'`, `$`, and `"` in it, with an `args` command that prints its
/// argument count and arguments, and an eval command. Returns (tempdir guard,
/// canonical root, init script for `shell`, PATH that finds the `zub` under
/// test).
fn awkward_program(shell: &str) -> (tempfile::TempDir, std::path::PathBuf, Vec<u8>, String) {
    let dir = tempdir().unwrap();
    let root = dir.path().join("it's a $dir \"x\"");
    let scaffold = Command::new(env!("CARGO_BIN_EXE_zub-scaffold"))
        .arg("rush")
        .arg("--dir")
        .arg(&root)
        .output()
        .unwrap();
    assert!(
        scaffold.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&scaffold.stderr)
    );
    // zub canonicalizes the root (e.g. /var -> /private/var on macOS).
    let root = root.canonicalize().unwrap();
    write_cmd(&root, "args", "#!/bin/sh\necho \"$#:[$1][$2][$3]\"\n");
    write_cmd(
        &root,
        "setvar",
        "#!/bin/sh\n#@ eval: true\necho \"export SETVAR='$1'\"\n",
    );
    let bin = Path::new(env!("CARGO_BIN_EXE_zub"));
    let init = Command::new(bin)
        .arg("-C")
        .arg(config_path(&root))
        .args(["init", "-", shell])
        .output()
        .unwrap();
    assert!(init.status.success());
    let path = format!(
        "{}:{}",
        bin.parent().unwrap().display(),
        std::env::var("PATH").unwrap_or_default()
    );
    (dir, root, init.stdout, path)
}

#[test]
fn init_bash_handles_awkward_root_and_empty_args() {
    let (dir, root, init, path) = awkward_program("bash");
    fs::write(dir.path().join("init.sh"), &init).unwrap();
    let script = "shopt -s expand_aliases\n\
                  source ./init.sh\n\
                  rush args a '' 'b c'\n\
                  rush setvar ok\n\
                  echo \"$SETVAR\"\n\
                  case \":$PATH:\" in *\":$ROOT/bin:\"*) echo path-ok ;; esac\n\
                  complete -p rush\n";
    let out = Command::new("bash")
        .current_dir(dir.path())
        .env("PATH", path)
        .env("ROOT", &root)
        .env_remove("ZUB_CONFIG")
        .args(["-c", script])
        .output()
        .unwrap();
    assert!(
        out.stderr.is_empty(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "3:[a][][b c]\nok\npath-ok\ncomplete -F _zub_complete rush\n"
    );
}

#[test]
fn init_zsh_handles_awkward_root_and_empty_args() {
    if Command::new("zsh").arg("-fc").arg("true").output().is_err() {
        eprintln!("skipping: zsh is not installed");
        return;
    }
    let (dir, root, init, path) = awkward_program("zsh");
    fs::write(dir.path().join("init.zsh"), &init).unwrap();
    let script = "autoload -U compinit && compinit -u -D\n\
                  source ./init.zsh\n\
                  rush args a '' 'b c'\n\
                  rush setvar ok\n\
                  echo \"$SETVAR\"\n\
                  (( ${fpath[(Ie)$ROOT/completions]} )) && echo fpath-ok\n\
                  echo \"$_comps[rush]\"\n";
    let out = Command::new("zsh")
        .current_dir(dir.path())
        .env("PATH", path)
        .env("ROOT", &root)
        .env_remove("ZUB_CONFIG")
        .args(["-fc", script])
        .output()
        .unwrap();
    assert!(
        out.stderr.is_empty(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "3:[a][][b c]\nok\nfpath-ok\n_rush\n"
    );
}

// --- init's eval wrapper ---

#[test]
fn init_wrapper_evals_nested_eval_command_in_bash() {
    let tree = program_tree("rush");
    let eval = |var: &str| format!("#!/bin/sh\n#@ eval: true\necho \"export {var}=\\\"$*\\\"\"\n");
    write_cmd(tree.path(), "top", &eval("TOP"));
    write_cmd(tree.path(), "db/cd", &eval("NESTED"));
    write_cmd(tree.path(), "db/x/y", &eval("DEEP"));
    let bin = Path::new(env!("CARGO_BIN_EXE_zub"));
    let init = Command::new(bin)
        .arg("-C")
        .arg(config_path(tree.path()))
        .args(["init", "-", "bash"])
        .output()
        .unwrap();
    assert!(init.status.success());
    fs::write(tree.path().join("init.sh"), &init.stdout).unwrap();

    // The wrapper calls `zub` from PATH; `cd` alone is not an eval command.
    let path = format!(
        "{}:{}",
        bin.parent().unwrap().display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let script = "shopt -s expand_aliases\n\
                  source ./init.sh 2>/dev/null\n\
                  rush top a\n\
                  rush db cd b c\n\
                  rush db x y d\n\
                  rush cd 2>/dev/null\n\
                  echo \"$TOP|$NESTED|$DEEP|$?\"\n";
    let out = Command::new("bash")
        .current_dir(tree.path())
        .env("PATH", path)
        .env_remove("ZUB_CONFIG")
        .args(["-c", script])
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "a|b c|d|127");
}
