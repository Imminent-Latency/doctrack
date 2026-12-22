//! `doctrack init --mode`, `doctrack mode` and `doctrack vault path` against
//! real git repos. Every test points doctrack's data folder at a temp folder
//! beside the repo, so nothing touches the real user's config.

mod common;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use common::*;
use dt_cli::mode::file_hashes;
use serde_json::Value;

fn json(out: &Output) -> Value {
    assert!(
        out.status.success(),
        "doctrack failed:\n{}\n{}",
        text(&out.stdout),
        text(&out.stderr)
    );
    serde_json::from_slice(&out.stdout)
        .unwrap_or_else(|e| panic!("bad json ({e}): {}", text(&out.stdout)))
}

fn vault_path(repo: &Repo) -> PathBuf {
    let out = repo.doctrack(&["vault", "path"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    PathBuf::from(text(&out.stdout).trim())
}

fn staged(repo: &Repo) -> String {
    text(&repo.ok(&["diff", "--cached", "--name-status"]).stdout)
}

fn exclude(repo: &Repo) -> String {
    std::fs::read_to_string(repo.root.join(".git/info/exclude")).unwrap_or_default()
}

fn hook(repo: &Repo, name: &str) -> String {
    std::fs::read_to_string(repo.root.join(".git/hooks").join(name)).unwrap_or_default()
}

fn has_merge_driver(repo: &Repo) -> bool {
    repo.git(&["config", "--local", "--get", "merge.doctrack.driver"])
        .status
        .success()
}

/// A repo with no vault and no doctrack hooks, for `init`.
fn empty_repo(name: &str) -> Repo {
    let repo = Repo::new(name);
    let out = repo.doctrack(&["mode", "personal"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let personal = vault_path(&repo);
    repo.commit("drop vault");
    let off = repo.doctrack(&["mode"]);
    assert!(off.status.success());
    std::fs::remove_dir_all(&personal).unwrap();
    std::fs::remove_dir_all(repo.data_dir()).unwrap();
    std::fs::write(repo.root.join(".git/info/exclude"), "").unwrap();
    assert!(!repo.root.join(".doctrack").exists());
    repo
}

#[test]
fn shared_to_personal_and_back_keeps_every_file() {
    let repo = Repo::new("mode-round-trip");
    repo.write(".doctrack/components/login.md", BASE_NOTE);
    repo.write(".doctrack/.cache/index.bin", "cache");
    repo.commit("more notes");
    let shared = repo.root.join(".doctrack");
    let before = file_hashes(&shared).unwrap();
    assert!(!before.keys().any(|k| k.starts_with(".cache")));

    let to_personal = json(&repo.doctrack(&["--json", "mode", "personal"]));
    assert_eq!(to_personal["changed"], true);
    assert_eq!(to_personal["to"], "personal");
    assert_eq!(to_personal["kept_shared"], false);
    assert_eq!(to_personal["files"], before.len());

    let personal = vault_path(&repo);
    assert!(
        personal.starts_with(repo.data_dir()),
        "{}",
        personal.display()
    );
    assert!(!shared.exists(), "the shared vault should be gone");
    assert_eq!(file_hashes(&personal).unwrap(), before);
    assert!(
        !personal.join(".cache").exists(),
        "the cache is rebuilt, not copied"
    );

    let removed = staged(&repo);
    for rel in before.keys() {
        assert!(
            removed.contains(&format!("D\t.doctrack/{rel}")),
            "{removed}"
        );
    }
    assert!(!hook(&repo, "pre-commit").contains("doctrack"));
    assert!(!hook(&repo, "pre-merge-commit").contains("doctrack"));
    assert!(!has_merge_driver(&repo));
    assert!(exclude(&repo).lines().any(|l| l == "/.doctrack/"));
    assert!(
        !std::fs::read_to_string(repo.root.join(".gitignore"))
            .unwrap_or_default()
            .contains(".doctrack"),
        "personal mode adds nothing to the committed .gitignore"
    );

    let validate = repo.doctrack(&["validate", "--all"]);
    assert!(validate.status.success(), "{}", text(&validate.stdout));
    repo.commit("vault goes personal");

    let to_shared = json(&repo.doctrack(&["--json", "mode", "shared"]));
    assert_eq!(to_shared["changed"], true);
    assert_eq!(to_shared["to"], "shared");
    assert_eq!(vault_path(&repo), repo.root.join(".doctrack"));
    assert_eq!(file_hashes(&shared).unwrap(), before);
    assert!(
        !personal.exists(),
        "the personal copy is removed once shared"
    );
    let added = staged(&repo);
    for rel in before.keys() {
        assert!(added.contains(&format!("A\t.doctrack/{rel}")), "{added}");
    }
    assert!(hook(&repo, "pre-commit").contains("doctrack validate --all"));
    assert!(has_merge_driver(&repo));
    assert!(!exclude(&repo).contains(".doctrack"));
    repo.commit("vault goes shared");
}

#[test]
fn personal_mode_never_stages_vault_files() {
    let repo = Repo::new("mode-personal-stage");
    assert!(repo.doctrack(&["mode", "personal"]).status.success());
    repo.commit("vault goes personal");
    let personal = vault_path(&repo);

    let note = personal.join("features/auth.md");
    let s = std::fs::read_to_string(&note).unwrap();
    std::fs::write(&note, s.replace("Base overview.", "New overview.")).unwrap();
    repo.write("src/a.rs", "pub fn g() {}\n");
    repo.commit("code change");

    assert_eq!(text(&repo.ok(&["ls-files", ".doctrack"]).stdout), "");
    assert_eq!(text(&repo.ok(&["status", "--porcelain"]).stdout), "");
    let changed = text(
        &repo
            .ok(&["show", "--name-only", "--format=", "HEAD"])
            .stdout,
    );
    assert_eq!(changed.trim(), "src/a.rs");
}

#[test]
fn init_makes_a_shared_vault_by_default() {
    let repo = empty_repo("init-shared");
    let out = repo.doctrack(&["--json", "init"]);
    let report = json(&out);
    assert_eq!(report["mode"], "shared");
    assert_eq!(report["created"], true);
    let ignore = repo.read(".doctrack/.gitignore");
    assert!(ignore.lines().any(|l| l == ".cache/"), "{ignore}");
    assert!(
        ignore.lines().any(|l| l == ".obsidian/workspace.json"),
        "{ignore}"
    );
    assert!(
        repo.root.join(".doctrack/_views.base").is_file(),
        "init should create _views.base"
    );
    assert!(hook(&repo, "pre-commit").contains("doctrack validate --all"));
    assert!(has_merge_driver(&repo));
    assert_eq!(vault_path(&repo), repo.root.join(".doctrack"));
}

#[test]
fn init_personal_puts_nothing_in_the_repo() {
    let repo = empty_repo("init-personal");
    let report = json(&repo.doctrack(&["--json", "init", "--mode", "personal"]));
    assert_eq!(report["mode"], "personal");
    let path = vault_path(&repo);
    assert!(path.starts_with(repo.data_dir()));
    assert!(path.is_dir());
    assert!(!repo.root.join(".doctrack").exists());
    assert!(!hook(&repo, "pre-commit").contains("doctrack"));
    assert_eq!(text(&repo.ok(&["status", "--porcelain"]).stdout), "");

    let again = json(&repo.doctrack(&["--json", "init", "--mode", "shared"]));
    assert_eq!(again["created"], false, "an existing vault is left alone");
    assert!(!repo.root.join(".doctrack").exists());
}

#[test]
fn going_personal_keeps_a_vault_other_people_write_to() {
    let repo = Repo::new("mode-keep-shared");
    repo.edit(
        ".doctrack/features/auth.md",
        "Base overview.",
        "Their overview.",
    );
    repo.ok(&["add", "-A"]);
    repo.ok(&[
        "-c",
        "user.email=teammate@doctrack.local",
        "commit",
        "-q",
        "-m",
        "teammate edit",
    ]);
    let shared = repo.root.join(".doctrack");
    let before = file_hashes(&shared).unwrap();

    let report = json(&repo.doctrack(&["--json", "mode", "personal"]));
    assert_eq!(report["kept_shared"], true);
    let warnings = report["warnings"].to_string();
    assert!(warnings.contains("drift"), "{warnings}");
    assert_eq!(
        file_hashes(&shared).unwrap(),
        before,
        "shared vault untouched"
    );
    assert_eq!(
        staged(&repo),
        "",
        "nothing staged when the shared vault stays"
    );
    assert!(hook(&repo, "pre-commit").contains("doctrack validate --all"));
    let personal = vault_path(&repo);
    assert_ne!(personal, shared);
    assert_eq!(file_hashes(&personal).unwrap(), before);

    // Hooks still check the committed vault, not the personal copy.
    std::fs::write(personal.join("features/auth.md"), "not a note").unwrap();
    repo.write("src/a.rs", "pub fn g() {}\n");
    repo.commit("code change passes the shared vault's checks");

    let back = repo.doctrack(&["mode", "shared"]);
    assert!(!back.status.success(), "a shared vault already exists");
    assert!(
        text(&back.stderr).contains(".doctrack"),
        "{}",
        text(&back.stderr)
    );
}

#[test]
fn keep_shared_flag_keeps_the_vault_for_a_solo_repo() {
    let repo = Repo::new("mode-keep-flag");
    let report = json(&repo.doctrack(&["--json", "mode", "personal", "--keep-shared"]));
    assert_eq!(report["kept_shared"], true);
    assert!(repo.root.join(".doctrack/features/auth.md").exists());
    assert_eq!(staged(&repo), "");
}

#[test]
fn mode_refuses_when_doctrack_vault_is_set() {
    let repo = Repo::new("mode-env");
    let other = repo.data_dir().join("elsewhere");
    std::fs::create_dir_all(&other).unwrap();
    let out = with_env(
        &repo,
        &[("DOCTRACK_VAULT", other.as_path())],
        &["mode", "personal"],
    );
    assert!(!out.status.success());
    assert!(
        text(&out.stderr).contains("DOCTRACK_VAULT"),
        "{}",
        text(&out.stderr)
    );
    assert!(repo.root.join(".doctrack").exists());

    let path = with_env(
        &repo,
        &[("DOCTRACK_VAULT", other.as_path())],
        &["vault", "path"],
    );
    assert!(path.status.success());
    assert_eq!(PathBuf::from(text(&path.stdout).trim()), other);
}

#[test]
fn vault_path_fails_when_there_is_no_vault() {
    let repo = empty_repo("vault-path-missing");
    let out = repo.doctrack(&["vault", "path"]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        PathBuf::from(text(&out.stdout).trim()),
        repo.root.join(".doctrack")
    );
}

#[test]
fn going_shared_moves_a_vault_with_errors_and_says_so() {
    let repo = Repo::new("mode-shared-invalid");
    assert!(repo.doctrack(&["mode", "personal"]).status.success());
    repo.commit("vault goes personal");
    let personal = vault_path(&repo);
    let note = personal.join("features/auth.md");
    let s = std::fs::read_to_string(&note).unwrap();
    std::fs::write(&note, s.replace("  - src/b.rs", "  - src/gone.rs")).unwrap();
    let before = file_hashes(&personal).unwrap();

    let report = json(&repo.doctrack(&["--json", "mode", "shared"]));
    let warnings = report["warnings"].to_string();
    assert!(warnings.contains("1 error"), "{warnings}");
    assert_eq!(file_hashes(&repo.root.join(".doctrack")).unwrap(), before);

    let commit = repo.git(&["commit", "-q", "-m", "share the vault"]);
    assert!(
        !commit.status.success(),
        "the pre-commit hook should block it"
    );
}

#[test]
fn init_local_gitignore_and_exclude_keep_skills_hooks_and_agents_md_clean() {
    // 1. `--gitignore` implies `--mode local`, writes `.gitignore`, and keeps
    //    skills, `.claude/settings.local.json`, and newly created hooks out of git
    //    without creating or editing `AGENTS.md` or `CLAUDE.md`.
    let repo = empty_repo("init-local-gitignore");
    repo.write(".gitignore", "target/\n");
    repo.commit("add base gitignore");

    let report = json(&repo.doctrack(&["--json", "init", "--gitignore"]));
    assert_eq!(report["mode"], "local");
    assert_eq!(report["created"], true);
    assert_eq!(vault_path(&repo), repo.root.join(".doctrack"));
    assert!(!hook(&repo, "pre-commit").contains("doctrack"));

    repo.write(".doctrack/features/auth.md", BASE_NOTE);

    let skill = json(&repo.doctrack(&["--json", "install-skill"]));
    assert_eq!(skill["scope"], "project");
    assert!(repo.root.join(".agents/skills/doctrack/SKILL.md").is_file());

    let claude_hooks = json(&repo.doctrack(&["--json", "setup-hooks", "claude"]));
    assert_eq!(
        claude_hooks["installed"][0]["path"],
        ".claude/settings.local.json"
    );
    assert!(!repo.root.join(".claude/settings.json").exists());
    assert!(repo.root.join(".claude/settings.local.json").is_file());

    let cursor_hooks = json(&repo.doctrack(&["--json", "setup-hooks", "cursor"]));
    assert_eq!(cursor_hooks["installed"][0]["path"], ".cursor/hooks.json");

    // `migrate` and `coverage` must not touch or complain about `AGENTS.md` / `CLAUDE.md`.
    let mig = json(&repo.doctrack(&["--json", "migrate"]));
    assert!(mig["instruction_case"].is_null(), "{mig}");
    assert!(!repo.root.join("AGENTS.md").exists());
    assert!(!repo.root.join("CLAUDE.md").exists());
    let cov = json(&repo.doctrack(&["--json", "coverage"]));
    let notices = cov["migration_notices"].to_string();
    assert!(
        !notices.contains("AGENTS.md"),
        "local mode should not require AGENTS.md: {notices}"
    );

    // Only `.gitignore` itself shows up before committing `.gitignore`.
    let dirty_before = text(&repo.ok(&["status", "--porcelain"]).stdout);
    assert_eq!(dirty_before.trim(), "M .gitignore", "{dirty_before}");
    repo.commit("commit optional doctrack gitignore block");
    assert_eq!(text(&repo.ok(&["status", "--porcelain"]).stdout), "");

    // 2. `--exclude` puts the block in `.git/info/exclude` with zero repo diff at all.
    let stealth = empty_repo("init-local-exclude");
    let rep2 = json(&stealth.doctrack(&["--json", "init", "--exclude"]));
    assert_eq!(rep2["mode"], "local");
    stealth.write(".doctrack/features/auth.md", BASE_NOTE);
    assert!(stealth.doctrack(&["install-skill"]).status.success());
    assert!(
        stealth
            .doctrack(&["setup-hooks", "claude"])
            .status
            .success()
    );
    assert_eq!(
        text(&stealth.ok(&["status", "--porcelain"]).stdout),
        "",
        "--exclude leaves zero modified or untracked files in git status"
    );
    assert!(exclude(&stealth).contains("# doctrack:start"));
    assert!(exclude(&stealth).contains("/.doctrack/"));
    assert!(exclude(&stealth).contains("/.agents/skills/doctrack/"));
}

#[test]
fn full_mode_matrix_shared_local_personal_and_ignore_target_switch() {
    let repo = Repo::new("mode-full-matrix");
    repo.write(".gitignore", "target/\n");
    repo.write(".doctrack/components/login.md", BASE_NOTE);
    repo.commit("base shared vault and gitignore");
    let shared_dir = repo.root.join(".doctrack");
    let before = file_hashes(&shared_dir).unwrap();

    // shared -> local (default: .gitignore)
    let to_local = json(&repo.doctrack(&["--json", "mode", "local"]));
    assert_eq!(to_local["from"], "shared");
    assert_eq!(to_local["to"], "local");
    assert_eq!(to_local["changed"], true);
    assert_eq!(vault_path(&repo), shared_dir);
    assert_eq!(file_hashes(&shared_dir).unwrap(), before);
    assert!(!hook(&repo, "pre-commit").contains("doctrack"));
    assert!(!has_merge_driver(&repo));
    assert!(repo.read(".gitignore").contains("# doctrack:start"));
    repo.commit("switch vault to local gitignore");
    assert_eq!(text(&repo.ok(&["ls-files", ".doctrack"]).stdout), "");
    assert_eq!(text(&repo.ok(&["status", "--porcelain"]).stdout), "");

    // local (.gitignore) -> local (--exclude) -> local (--gitignore)
    let to_excl = json(&repo.doctrack(&["--json", "mode", "local", "--exclude"]));
    assert_eq!(to_excl["changed"], true);
    assert_eq!(repo.read(".gitignore"), "target/\n");
    assert!(exclude(&repo).contains("# doctrack:start"));
    repo.commit("move local ignores to info/exclude");

    let back_gi = json(&repo.doctrack(&["--json", "mode", "local", "--gitignore"]));
    assert_eq!(back_gi["changed"], true);
    assert!(repo.read(".gitignore").contains("# doctrack:start"));
    assert!(!exclude(&repo).contains(".doctrack"));
    repo.commit("move local ignores back to .gitignore");

    // local -> personal
    let to_personal = json(&repo.doctrack(&["--json", "mode", "personal"]));
    assert_eq!(to_personal["from"], "local");
    assert_eq!(to_personal["to"], "personal");
    let personal_dir = vault_path(&repo);
    assert!(personal_dir.starts_with(repo.data_dir()));
    assert!(!shared_dir.exists());
    assert_eq!(file_hashes(&personal_dir).unwrap(), before);
    assert_eq!(repo.read(".gitignore"), "target/\n");
    repo.commit("switch local to personal");

    // personal -> local (--exclude)
    let p_to_local = json(&repo.doctrack(&["--json", "mode", "local", "--exclude"]));
    assert_eq!(p_to_local["from"], "personal");
    assert_eq!(p_to_local["to"], "local");
    assert!(!personal_dir.exists());
    assert_eq!(vault_path(&repo), shared_dir);
    assert_eq!(file_hashes(&shared_dir).unwrap(), before);
    assert_eq!(repo.read(".gitignore"), "target/\n");
    assert!(exclude(&repo).contains("# doctrack:start"));

    // local -> shared restores exact original .gitignore, hooks, and tracked files
    let l_to_shared = json(&repo.doctrack(&["--json", "mode", "shared"]));
    assert_eq!(l_to_shared["from"], "local");
    assert_eq!(l_to_shared["to"], "shared");
    assert!(!exclude(&repo).contains(".doctrack"));
    assert_eq!(repo.read(".gitignore"), "target/\n");
    assert!(hook(&repo, "pre-commit").contains("doctrack validate --all"));
    assert!(has_merge_driver(&repo));
    assert_eq!(file_hashes(&shared_dir).unwrap(), before);
    repo.commit("restore shared vault");
    assert_eq!(text(&repo.ok(&["status", "--porcelain"]).stdout), "");
}

#[test]
fn shared_to_local_refuses_when_teammates_committed_to_vault() {
    let repo = Repo::new("mode-local-teammate-refusal");
    repo.edit(
        ".doctrack/features/auth.md",
        "Base overview.",
        "Teammate overview.",
    );
    repo.ok(&["add", "-A"]);
    repo.ok(&[
        "-c",
        "user.email=teammate@doctrack.local",
        "commit",
        "-q",
        "-m",
        "teammate edit",
    ]);

    let out = repo.doctrack(&["mode", "local"]);
    assert!(!out.status.success());
    let err = text(&out.stderr);
    assert!(
        err.contains("personal --keep-shared"),
        "expected guidance to use personal --keep-shared, got: {err}"
    );
    assert_eq!(json(&repo.doctrack(&["--json", "mode"]))["to"], "shared");
}

#[test]
fn install_skill_exclude_on_shared_repo_ignores_only_skills() {
    let repo = Repo::new("install-skill-exclude-shared");
    let rep = json(&repo.doctrack(&["--json", "install-skill", "--exclude"]));
    assert_eq!(rep["ignore_updated"], ".git/info/exclude");
    assert!(exclude(&repo).contains("/.agents/skills/doctrack/"));
    assert!(!exclude(&repo).contains("/.doctrack/"));
    assert_eq!(
        json(&repo.doctrack(&["--json", "mode"]))["to"],
        "shared",
        "ignoring skills alone must leave the shared vault in shared mode"
    );
    assert_eq!(text(&repo.ok(&["status", "--porcelain"]).stdout), "");
}

fn with_env(repo: &Repo, vars: &[(&str, &Path)], args: &[&str]) -> Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_doctrack"));
    cmd.args(args)
        .current_dir(&repo.root)
        .env("PATH", &repo.path)
        .env("DOCTRACK_ROOT", &repo.root)
        .env("DOCTRACK_NO_UPDATE_CHECK", "1")
        .env("DOCTRACK_DATA_DIR", repo.data_dir());
    for (k, v) in vars {
        cmd.env(k, v);
    }
    cmd.output().unwrap()
}
