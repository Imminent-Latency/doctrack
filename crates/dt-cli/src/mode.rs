//! `doctrack init`, `doctrack mode` and `doctrack vault path`.
//!
//! - `shared`: `.doctrack/` in the repo, committed, with git hooks and the
//!   merge driver.
//! - `local`: `.doctrack/` in the repo, ignored via `.gitignore` (default) or
//!   `.git/info/exclude` (`--exclude`), alongside project skills and local
//!   settings.
//! - `personal`: stored outside the repo in doctrack's data folder; nothing in
//!   the repo points at it.
//!
//! Switching between directories copies every file, checks SHA-256 hashes on
//! both sides, and only then removes the old folder. doctrack stages git index
//! changes and never commits.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};
use dt_index::vault_location::{self, Mode, REPO_FILE, SHARED_DIR, Source, VaultLocation};
use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::hooks;
use crate::ignore::{
    self, IgnoreTarget, LOCAL_MODE_IGNORE_ENTRIES, remove_file_ignores, resolve_git_exclude_path,
    upsert_file_entries, upsert_target_entries,
};

/// Folders and files that are never copied: the index cache is rebuilt, and
/// the repo record belongs to one personal vault.
const SKIP: &[&str] = &[".cache", REPO_FILE];

/// The vault's own `.gitignore`: Obsidian's per-person files and the cache.
/// Matches the list in the skill's init workflow.
const VAULT_GITIGNORE: &str = ".obsidian/workspace.json\n.obsidian/workspace-mobile.json\n.obsidian/appearance.json\n.obsidian/hotkeys.json\n.obsidian/app.json\n.obsidian/graph.json\n.cache/\n";

#[derive(Debug, Serialize)]
pub struct VaultPathReport {
    pub path: PathBuf,
    pub mode: Mode,
    pub source: Source,
    pub exists: bool,
}

pub fn vault_path(root: &Path) -> VaultPathReport {
    let VaultLocation {
        path,
        mode,
        source,
        exists,
    } = vault_location::locate(root);
    VaultPathReport {
        path,
        mode,
        source,
        exists,
    }
}

pub fn format_vault_path(r: &VaultPathReport) -> String {
    r.path.display().to_string()
}

#[derive(Debug, Serialize)]
pub struct InitReport {
    pub path: PathBuf,
    pub mode: Mode,
    pub created: bool,
    pub hooks: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub edited: Vec<String>,
    pub notes: Vec<String>,
}

/// Create an empty vault in `mode` with default ignore settings.
pub fn init(root: &Path, mode: Mode) -> Result<InitReport> {
    init_with_options(root, mode, None)
}

/// Create an empty vault in `mode`. A project that already has a vault is
/// left as it is.
pub fn init_with_options(
    root: &Path,
    mode: Mode,
    ignore_target: Option<IgnoreTarget>,
) -> Result<InitReport> {
    if mode == Mode::Shared && ignore_target.is_some() {
        bail!(
            "`--gitignore` and `--exclude` cannot be combined with `--mode shared` (use `--mode local` or `--mode personal`)"
        );
    }
    let loc = vault_location::locate(root);
    if loc.exists {
        return Ok(InitReport {
            path: loc.path,
            mode: loc.mode,
            created: false,
            hooks: Vec::new(),
            edited: Vec::new(),
            notes: vec![format!(
                "This project already has a {} vault. Use `doctrack mode` to switch.",
                loc.mode.as_str()
            )],
        });
    }
    if loc.source == Source::Env {
        bail!(
            "DOCTRACK_VAULT points at a folder that doesn't exist; create it or unset DOCTRACK_VAULT"
        );
    }
    let mut report = InitReport {
        path: PathBuf::new(),
        mode,
        created: true,
        hooks: Vec::new(),
        edited: Vec::new(),
        notes: Vec::new(),
    };
    match mode {
        Mode::Shared => {
            // If `.doctrack/` was previously ignored before a vault existed,
            // clean those rules so the new shared vault is visible to git.
            let _ = clean_all_doctrack_ignores(root, false, &mut report.edited)?;
            let vault = root.join(SHARED_DIR);
            std::fs::create_dir_all(&vault)?;
            std::fs::write(vault.join(".gitignore"), VAULT_GITIGNORE)?;
            if is_git_repo(root) {
                let (installed, notes) = hooks::install_shared_git_hooks(root)?;
                report.hooks = installed.into_iter().map(|h| h.path).collect();
                report.notes.extend(notes);
            }
            report.path = vault;
        }
        Mode::Local => {
            let target = ignore_target
                .or_else(|| ignore::detect_active_target(root))
                .unwrap_or(IgnoreTarget::Gitignore);
            // Resolve target before creating directories so `--exclude` outside
            // a git repo fails cleanly without leaving half-initialized files.
            let (_, changed) = upsert_target_entries(root, target, LOCAL_MODE_IGNORE_ENTRIES)?;
            if changed {
                report
                    .edited
                    .push(format!("added doctrack ignore block to {}", target.label()));
            }
            let vault = root.join(SHARED_DIR);
            std::fs::create_dir_all(&vault)?;
            std::fs::write(vault.join(".gitignore"), VAULT_GITIGNORE)?;
            report.path = vault;
        }
        Mode::Personal => {
            if let Some(target) = ignore_target {
                let (_, changed) = upsert_target_entries(root, target, LOCAL_MODE_IGNORE_ENTRIES)?;
                if changed {
                    report
                        .edited
                        .push(format!("added doctrack ignore block to {}", target.label()));
                }
            }
            let vault = personal_dir(root)?;
            std::fs::create_dir_all(&vault)?;
            vault_location::register(root, &vault)?;
            report.path = vault;
        }
    }
    crate::reconcile::VaultConfig::for_new_vault().write(&report.path)?;
    let views = report.path.join(crate::properties::VIEWS_FILE);
    if !views.exists() {
        std::fs::write(&views, crate::properties::VIEWS_BASE)
            .with_context(|| format!("writing {}", views.display()))?;
    }
    Ok(report)
}

pub fn format_init(r: &InitReport) -> String {
    let mut out = if r.created {
        format!(
            "Doctrack: created a {} vault at {}\n",
            r.mode.as_str(),
            r.path.display()
        )
    } else {
        format!("Doctrack: vault already at {}\n", r.path.display())
    };
    if !r.hooks.is_empty() {
        out.push_str(&format!("Installed git hooks: {}\n", r.hooks.join(", ")));
    }
    for e in &r.edited {
        out.push_str(&format!("Edited: {e}\n"));
    }
    for n in &r.notes {
        out.push_str(n);
        out.push('\n');
    }
    out
}

#[derive(Debug, Default, Serialize)]
pub struct ModeReport {
    pub from: Option<Mode>,
    pub to: Option<Mode>,
    pub changed: bool,
    pub vault: PathBuf,
    pub previous: Option<PathBuf>,
    pub files: usize,
    /// The repo's shared vault was kept because others use it.
    pub kept_shared: bool,
    pub staged: Vec<String>,
    pub removed: Vec<String>,
    pub installed: Vec<String>,
    /// Ignore files changed so git sees, or doesn't see, the vault.
    pub edited: Vec<String>,
    pub warnings: Vec<String>,
}

/// `doctrack mode` with no argument: say which mode the project uses.
pub fn current(root: &Path) -> ModeReport {
    let loc = vault_location::locate(root);
    ModeReport {
        from: Some(loc.mode),
        to: Some(loc.mode),
        vault: loc.path,
        ..ModeReport::default()
    }
}

pub fn set_mode(root: &Path, to: Mode, keep_shared: bool) -> Result<ModeReport> {
    set_mode_with_options(root, to, keep_shared, None)
}

pub fn set_mode_with_options(
    root: &Path,
    to: Mode,
    keep_shared: bool,
    ignore_target: Option<IgnoreTarget>,
) -> Result<ModeReport> {
    if to == Mode::Shared && ignore_target.is_some() {
        bail!("`--gitignore` and `--exclude` cannot be combined with `mode shared`");
    }
    if keep_shared && to != Mode::Personal {
        bail!("`--keep-shared` goes with `mode personal`");
    }

    let loc = vault_location::locate(root);
    if loc.source == Source::Env {
        bail!("DOCTRACK_VAULT is set, so doctrack can't move the vault; unset it first");
    }
    if !loc.exists {
        bail!(
            "no vault yet; run `doctrack init --mode {}` to make one",
            to.as_str()
        );
    }

    if loc.mode == to {
        if to == Mode::Local
            && let Some(want) = ignore_target
            && ignore::detect_active_target(root) != Some(want)
        {
            return switch_local_ignore_target(root, &loc.path, want);
        }
        if to == Mode::Personal
            && let Some(want) = ignore_target
        {
            return apply_personal_ignore_target(root, &loc.path, want);
        }
        return Ok(ModeReport {
            from: Some(to),
            to: Some(to),
            vault: loc.path,
            ..ModeReport::default()
        });
    }

    match (loc.mode, to) {
        (Mode::Shared, Mode::Personal) => shared_to_personal(root, keep_shared, ignore_target),
        (Mode::Personal, Mode::Shared) => personal_to_shared(root, &loc.path),
        (Mode::Shared, Mode::Local) => {
            shared_to_local(root, ignore_target.unwrap_or(IgnoreTarget::Gitignore))
        }
        (Mode::Local, Mode::Shared) => local_to_shared(root),
        (Mode::Local, Mode::Personal) => local_to_personal(root, ignore_target),
        (Mode::Personal, Mode::Local) => personal_to_local(
            root,
            &loc.path,
            ignore_target.unwrap_or(IgnoreTarget::Gitignore),
        ),
        _ => unreachable!(),
    }
}

fn switch_local_ignore_target(root: &Path, vault: &Path, want: IgnoreTarget) -> Result<ModeReport> {
    let mut report = ModeReport {
        from: Some(Mode::Local),
        to: Some(Mode::Local),
        changed: true,
        vault: vault.to_path_buf(),
        files: file_hashes(vault)?.len(),
        ..ModeReport::default()
    };
    apply_local_ignore_target(root, want, &mut report)?;
    Ok(report)
}

fn apply_personal_ignore_target(
    root: &Path,
    vault: &Path,
    want: IgnoreTarget,
) -> Result<ModeReport> {
    let (_, changed) = upsert_target_entries(root, want, LOCAL_MODE_IGNORE_ENTRIES)?;
    let mut report = ModeReport {
        from: Some(Mode::Personal),
        to: Some(Mode::Personal),
        changed,
        vault: vault.to_path_buf(),
        ..ModeReport::default()
    };
    if changed {
        report
            .edited
            .push(format!("added doctrack ignore block to {}", want.label()));
        if want == IgnoreTarget::Gitignore && is_git_repo(root) {
            git(root, &["add", "--", ".gitignore"])?;
            report.staged.push(".gitignore".to_string());
        }
    }
    Ok(report)
}

fn apply_local_ignore_target(
    root: &Path,
    want: IgnoreTarget,
    report: &mut ModeReport,
) -> Result<()> {
    let (_, added) = upsert_target_entries(root, want, LOCAL_MODE_IGNORE_ENTRIES)?;
    if added {
        report
            .edited
            .push(format!("added doctrack ignore block to {}", want.label()));
    }
    match want {
        IgnoreTarget::Gitignore => {
            if let Some(exclude) = resolve_git_exclude_path(root)
                && remove_file_ignores(&exclude, false)?
            {
                report
                    .edited
                    .push("removed doctrack ignore rules from .git/info/exclude".to_string());
            }
            if is_git_repo(root) && root.join(".gitignore").exists() {
                git(root, &["add", "--", ".gitignore"])?;
                report.staged.push(".gitignore".to_string());
            }
        }
        IgnoreTarget::Exclude => {
            let gi_path = root.join(".gitignore");
            let gi_tracked = is_tracked(root, ".gitignore");
            if remove_file_ignores(&gi_path, !gi_tracked)? {
                report
                    .edited
                    .push("removed doctrack ignore rules from .gitignore".to_string());
                if gi_tracked && is_git_repo(root) {
                    git(root, &["add", "--", ".gitignore"])?;
                    report.staged.push(".gitignore".to_string());
                }
            }
        }
    }
    Ok(())
}

/// Remove doctrack ignore blocks and bare `.doctrack/` lines from `.gitignore`
/// and `.git/info/exclude`. Returns true when `.gitignore` changed and should
/// be staged if tracked.
fn clean_all_doctrack_ignores(
    root: &Path,
    stage_tracked_gitignore: bool,
    edited: &mut Vec<String>,
) -> Result<bool> {
    let gi_path = root.join(".gitignore");
    let gi_tracked = is_tracked(root, ".gitignore");
    let mut staged_gi = false;
    if remove_file_ignores(&gi_path, !gi_tracked)? {
        edited.push(".doctrack/ taken out of .gitignore".to_string());
        if stage_tracked_gitignore && gi_tracked && is_git_repo(root) {
            git(root, &["add", "--", ".gitignore"])?;
            staged_gi = true;
        }
    }
    if let Some(exclude) = resolve_git_exclude_path(root)
        && remove_file_ignores(&exclude, false)?
    {
        edited.push("/.doctrack/ taken out of .git/info/exclude".to_string());
    }
    Ok(staged_gi)
}

fn shared_to_local(root: &Path, target: IgnoreTarget) -> Result<ModeReport> {
    let shared = root.join(SHARED_DIR);
    if !shared.is_dir() {
        bail!("no vault at .doctrack/; run `doctrack init --mode local` to make one");
    }
    let others = other_authors(root);
    if !others.is_empty() {
        bail!(
            "other contributors have committed to .doctrack/ ({}); switching to `local` would stage removing the shared vault for everyone. Use `doctrack mode personal --keep-shared` instead.",
            others.join(", ")
        );
    }

    // Validate `target` before modifying git state (e.g. `--exclude` outside a git repo).
    let _ = target.resolve_path(root)?;

    let mut report = ModeReport {
        from: Some(Mode::Shared),
        to: Some(Mode::Local),
        changed: true,
        vault: shared.clone(),
        files: file_hashes(&shared)?.len(),
        ..ModeReport::default()
    };

    if is_tracked(root, SHARED_DIR) {
        git(root, &["rm", "-r", "-q", "--cached", "--", SHARED_DIR])?;
        report
            .staged
            .push("removal of .doctrack/ (kept on disk)".to_string());
    }
    report.removed = hooks::remove_git_hooks(root)?;
    apply_local_ignore_target(root, target, &mut report)?;

    if !report.staged.is_empty() {
        report.warnings.push(
            "Commit the staged changes when you're ready. doctrack doesn't commit for you."
                .to_string(),
        );
    }
    Ok(report)
}

fn local_to_shared(root: &Path) -> Result<ModeReport> {
    let shared = root.join(SHARED_DIR);
    if !shared.is_dir() {
        bail!("no vault at .doctrack/; run `doctrack init --mode shared` to make one");
    }
    let validation = crate::commands::validate(root, None)?;

    let mut report = ModeReport {
        from: Some(Mode::Local),
        to: Some(Mode::Shared),
        changed: true,
        vault: shared.clone(),
        files: file_hashes(&shared)?.len(),
        ..ModeReport::default()
    };
    if validation.error_count > 0 {
        report.warnings.push(format!(
            "`doctrack validate --all` finds {} error(s) in this vault. The pre-commit hook blocks the commit until they're fixed.",
            validation.error_count
        ));
    }

    ensure_vault_gitignore(&shared)?;

    if clean_all_doctrack_ignores(root, true, &mut report.edited)? {
        report.staged.push(".gitignore".to_string());
    }

    if is_git_repo(root) {
        let (installed, notes) = hooks::install_shared_git_hooks(root)?;
        report.installed = installed.into_iter().map(|h| h.path).collect();
        report.warnings.extend(notes);
        git(root, &["add", "--", SHARED_DIR])?;
        report.staged.push(".doctrack/".to_string());
        report.warnings.push(
            "Commit the staged vault when you're ready. doctrack doesn't commit for you."
                .to_string(),
        );
    }
    Ok(report)
}

fn shared_to_personal(
    root: &Path,
    keep_shared: bool,
    ignore_target: Option<IgnoreTarget>,
) -> Result<ModeReport> {
    let shared = root.join(SHARED_DIR);
    if !shared.is_dir() {
        bail!("no vault at .doctrack/; run `doctrack init --mode personal` to make one");
    }
    let target = personal_dir(root)?;
    if target.exists() && std::fs::read_dir(&target)?.next().is_some() {
        bail!(
            "{} already holds files; move or delete it first",
            target.display()
        );
    }
    if let Some(ig) = ignore_target {
        let _ = ig.resolve_path(root)?;
    }

    let mut report = ModeReport {
        from: Some(Mode::Shared),
        to: Some(Mode::Personal),
        changed: true,
        vault: target.clone(),
        previous: Some(shared.clone()),
        ..ModeReport::default()
    };

    let others = other_authors(root);
    report.kept_shared = keep_shared || !others.is_empty();

    report.files = copy_verified(&shared, &target)?;
    vault_location::register(root, &target)?;

    if report.kept_shared {
        let who = if others.is_empty() {
            String::new()
        } else {
            format!(" Other people have changed it ({}).", others.join(", "))
        };
        report.warnings.push(format!(
            "The shared vault stays in .doctrack/ for your teammates, and the git hooks stay to check it.{who} Your personal vault is a separate copy, and the two will drift apart."
        ));
        return Ok(report);
    }

    if is_tracked(root, SHARED_DIR) {
        git(root, &["rm", "-r", "-q", "--cached", "--", SHARED_DIR])?;
        report.staged.push("removal of .doctrack/".to_string());
    }
    std::fs::remove_dir_all(&shared).with_context(|| format!("removing {}", shared.display()))?;
    report.removed = hooks::remove_git_hooks(root)?;

    match ignore_target {
        Some(ig) => {
            let (_, changed) = upsert_target_entries(root, ig, LOCAL_MODE_IGNORE_ENTRIES)?;
            if changed {
                report
                    .edited
                    .push(format!("added doctrack ignore block to {}", ig.label()));
                if ig == IgnoreTarget::Gitignore && is_git_repo(root) {
                    git(root, &["add", "--", ".gitignore"])?;
                    report.staged.push(".gitignore".to_string());
                }
            }
        }
        None => {
            if let Some(exclude) = resolve_git_exclude_path(root)
                && upsert_file_entries(&exclude, &["/.doctrack/"])?
            {
                report.edited.push(
                    "/.doctrack/ added to .git/info/exclude, so a stray copy isn't committed"
                        .to_string(),
                );
            }
        }
    }
    if !report.staged.is_empty() {
        report.warnings.push(
            "Commit the staged removal when you're ready. doctrack doesn't commit for you."
                .to_string(),
        );
    }
    Ok(report)
}

fn local_to_personal(root: &Path, ignore_target: Option<IgnoreTarget>) -> Result<ModeReport> {
    let local_vault = root.join(SHARED_DIR);
    if !local_vault.is_dir() {
        bail!("no vault at .doctrack/; run `doctrack init --mode personal` to make one");
    }
    let target = personal_dir(root)?;
    if target.exists() && std::fs::read_dir(&target)?.next().is_some() {
        bail!(
            "{} already holds files; move or delete it first",
            target.display()
        );
    }
    if let Some(ig) = ignore_target {
        let _ = ig.resolve_path(root)?;
    }

    let mut report = ModeReport {
        from: Some(Mode::Local),
        to: Some(Mode::Personal),
        changed: true,
        vault: target.clone(),
        previous: Some(local_vault.clone()),
        ..ModeReport::default()
    };

    report.files = copy_verified(&local_vault, &target)?;
    vault_location::register(root, &target)?;

    if is_tracked(root, SHARED_DIR) {
        git(root, &["rm", "-r", "-q", "--cached", "--", SHARED_DIR])?;
        report.staged.push("removal of .doctrack/".to_string());
    }
    std::fs::remove_dir_all(&local_vault)
        .with_context(|| format!("removing {}", local_vault.display()))?;
    report.removed = hooks::remove_git_hooks(root)?;

    match ignore_target {
        Some(IgnoreTarget::Gitignore) => {
            let (_, changed) =
                upsert_target_entries(root, IgnoreTarget::Gitignore, LOCAL_MODE_IGNORE_ENTRIES)?;
            if changed {
                report
                    .edited
                    .push("added doctrack ignore block to .gitignore".to_string());
            }
        }
        Some(IgnoreTarget::Exclude) => {
            apply_local_ignore_target(root, IgnoreTarget::Exclude, &mut report)?;
        }
        None => {
            let gi_path = root.join(".gitignore");
            let gi_tracked = is_tracked(root, ".gitignore");
            if remove_file_ignores(&gi_path, !gi_tracked)? {
                report
                    .edited
                    .push("removed doctrack ignore rules from .gitignore".to_string());
                if gi_tracked && is_git_repo(root) {
                    git(root, &["add", "--", ".gitignore"])?;
                    report.staged.push(".gitignore".to_string());
                }
            }
            if let Some(exclude) = resolve_git_exclude_path(root)
                && upsert_file_entries(&exclude, &["/.doctrack/"])?
            {
                report.edited.push(
                    "/.doctrack/ added to .git/info/exclude, so a stray copy isn't committed"
                        .to_string(),
                );
            }
        }
    }
    Ok(report)
}

fn personal_to_local(root: &Path, personal: &Path, target: IgnoreTarget) -> Result<ModeReport> {
    if !personal.is_dir() {
        bail!(
            "the personal vault at {} is missing; run `doctrack init --mode local` to start a new one",
            personal.display()
        );
    }
    let local_vault = root.join(SHARED_DIR);
    if local_vault.exists() {
        bail!(
            "the repo already has a vault in .doctrack/. doctrack can't merge a personal vault into it; move or delete one of them first"
        );
    }
    let _ = target.resolve_path(root)?;

    let mut report = ModeReport {
        from: Some(Mode::Personal),
        to: Some(Mode::Local),
        changed: true,
        vault: local_vault.clone(),
        previous: Some(personal.to_path_buf()),
        ..ModeReport::default()
    };

    report.files = copy_verified(personal, &local_vault)?;
    ensure_vault_gitignore(&local_vault)?;
    vault_location::unregister(root)?;
    std::fs::remove_dir_all(personal)
        .with_context(|| format!("removing {}", personal.display()))?;

    apply_local_ignore_target(root, target, &mut report)?;
    Ok(report)
}

fn personal_to_shared(root: &Path, personal: &Path) -> Result<ModeReport> {
    if !personal.is_dir() {
        bail!(
            "the personal vault at {} is missing; run `doctrack init --mode shared` to start a new one",
            personal.display()
        );
    }
    let shared = root.join(SHARED_DIR);
    if shared.exists() {
        bail!(
            "the repo already has a shared vault in .doctrack/. doctrack 4.2 can't merge a personal vault into it; move or delete one of them first"
        );
    }
    // Errors don't block the move: the files are copied as they are, and the
    // pre-commit hook stops the commit until they're fixed.
    let validation = crate::commands::validate(root, None)?;

    let mut report = ModeReport {
        from: Some(Mode::Personal),
        to: Some(Mode::Shared),
        changed: true,
        vault: shared.clone(),
        previous: Some(personal.to_path_buf()),
        ..ModeReport::default()
    };
    if validation.error_count > 0 {
        report.warnings.push(format!(
            "`doctrack validate --all` finds {} error(s) in this vault. The pre-commit hook blocks the commit until they're fixed.",
            validation.error_count
        ));
    }
    report.files = copy_verified(personal, &shared)?;
    ensure_vault_gitignore(&shared)?;
    vault_location::unregister(root)?;
    std::fs::remove_dir_all(personal)
        .with_context(|| format!("removing {}", personal.display()))?;

    if clean_all_doctrack_ignores(root, true, &mut report.edited)? {
        report.staged.push(".gitignore".to_string());
    }

    if is_git_repo(root) {
        let (installed, notes) = hooks::install_shared_git_hooks(root)?;
        report.installed = installed.into_iter().map(|h| h.path).collect();
        report.warnings.extend(notes);
        git(root, &["add", "--", SHARED_DIR])?;
        report.staged.push(".doctrack/".to_string());
        report.warnings.push(
            "Commit the staged vault when you're ready. doctrack doesn't commit for you."
                .to_string(),
        );
    }
    Ok(report)
}

fn ensure_vault_gitignore(vault: &Path) -> Result<()> {
    let gi = vault.join(".gitignore");
    if !gi.exists() {
        std::fs::write(&gi, VAULT_GITIGNORE)
            .with_context(|| format!("writing {}", gi.display()))?;
    }
    Ok(())
}

pub fn format_mode(r: &ModeReport) -> String {
    let mode = |m: Option<Mode>| m.map(Mode::as_str).unwrap_or("none");
    if !r.changed {
        return format!("Doctrack: {} vault at {}\n", mode(r.to), r.vault.display());
    }
    let mut out = if r.from == r.to {
        format!(
            "Doctrack: updated {} vault at {}.\n",
            mode(r.to),
            r.vault.display()
        )
    } else if r.previous.is_some() {
        format!(
            "Doctrack: switched from {} to {}. Copied {} file(s) to {} and checked each one.\n",
            mode(r.from),
            mode(r.to),
            r.files,
            r.vault.display()
        )
    } else {
        format!(
            "Doctrack: switched from {} to {} ({} file(s) at {}).\n",
            mode(r.from),
            mode(r.to),
            r.files,
            r.vault.display()
        )
    };
    for s in &r.staged {
        out.push_str(&format!("  staged: {s}\n"));
    }
    for s in &r.removed {
        out.push_str(&format!("  removed: {s}\n"));
    }
    for s in &r.installed {
        out.push_str(&format!("  installed: {s}\n"));
    }
    for s in &r.edited {
        out.push_str(&format!("  edited: {s}\n"));
    }
    for w in &r.warnings {
        out.push_str(w);
        out.push('\n');
    }
    out
}

fn personal_dir(root: &Path) -> Result<PathBuf> {
    vault_location::personal_vault_dir(root)
        .context("no data folder for the personal vault: set HOME or DOCTRACK_DATA_DIR")
}

/// Every file under `dir` that is copied, by path relative to `dir`, with
/// its SHA-256.
pub fn file_hashes(dir: &Path) -> Result<BTreeMap<String, String>> {
    let mut out = BTreeMap::new();
    for entry in walkdir::WalkDir::new(dir).into_iter().filter_entry(|e| {
        e.depth() != 1 || !SKIP.contains(&e.file_name().to_string_lossy().as_ref())
    }) {
        let entry = entry?;
        if !entry.file_type().is_file() {
            continue;
        }
        let rel = entry
            .path()
            .strip_prefix(dir)
            .unwrap_or(entry.path())
            .to_string_lossy()
            .replace('\\', "/");
        let bytes = std::fs::read(entry.path())?;
        out.insert(rel, format!("{:x}", Sha256::digest(&bytes)));
    }
    Ok(out)
}

/// Copy `from` to `to` and check that `to` has the same files with the same
/// content. On a mismatch the copy is removed and nothing else changes.
fn copy_verified(from: &Path, to: &Path) -> Result<usize> {
    let before = file_hashes(from)?;
    for rel in before.keys() {
        let dest = to.join(rel);
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::copy(from.join(rel), &dest).with_context(|| format!("copying {rel}"))?;
    }
    std::fs::create_dir_all(to)?;
    let after = file_hashes(to)?;
    if after != before {
        let _ = std::fs::remove_dir_all(to);
        bail!(
            "the copy in {} didn't match the vault; nothing was changed",
            to.display()
        );
    }
    Ok(before.len())
}

fn is_git_repo(root: &Path) -> bool {
    Command::new("git")
        .args(["rev-parse", "--git-dir"])
        .current_dir(root)
        .output()
        .is_ok_and(|o| o.status.success())
}

fn git(root: &Path, args: &[&str]) -> Result<String> {
    let out = Command::new("git")
        .args(args)
        .current_dir(root)
        .output()
        .with_context(|| format!("running git {}", args.join(" ")))?;
    if !out.status.success() {
        bail!(
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(String::from_utf8_lossy(&out.stdout).to_string())
}

fn is_tracked(root: &Path, rel: &str) -> bool {
    git(root, &["ls-files", "--", rel]).is_ok_and(|s| !s.trim().is_empty())
}

/// Emails of anyone but this user who committed to the shared vault.
fn other_authors(root: &Path) -> Vec<String> {
    if !is_git_repo(root) {
        return Vec::new();
    }
    let me = git(root, &["config", "user.email"])
        .map(|s| s.trim().to_string())
        .ok()
        .filter(|s| !s.is_empty())
        .or_else(|| std::env::var("GIT_AUTHOR_EMAIL").ok())
        .unwrap_or_default();
    let Ok(log) = git(root, &["log", "--format=%ae", "--", SHARED_DIR]) else {
        return Vec::new();
    };
    let mut out: Vec<String> = log
        .lines()
        .map(str::trim)
        .filter(|e| !e.is_empty() && *e != me)
        .map(str::to_string)
        .collect();
    out.sort();
    out.dedup();
    out
}
