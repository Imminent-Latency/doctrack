//! Managed `# doctrack:start` ... `# doctrack:end` ignore blocks in
//! `.gitignore` and `.git/info/exclude`.

use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};
use dt_index::gitignore::{GitIgnore, git_exclude_paths};
use serde::{Deserialize, Serialize};

pub const IGNORE_MARKER_START: &str = "# doctrack:start";
pub const IGNORE_MARKER_END: &str = "# doctrack:end";

/// Entries ignored for project-local skills and local Claude settings.
pub const SKILL_IGNORE_ENTRIES: &[&str] = &[
    "/.agents/skills/doctrack/",
    "/.claude/skills/doctrack",
    "/.claude/settings.local.json",
];

/// Entries ignored for an in-repo `local` vault and its accompanying files.
pub const LOCAL_MODE_IGNORE_ENTRIES: &[&str] = &[
    "/.doctrack/",
    "/.agents/skills/doctrack/",
    "/.claude/skills/doctrack",
    "/.claude/settings.local.json",
];

/// Bare `.doctrack` ignore lines that may exist outside a marker block.
pub const BARE_VAULT_IGNORE_LINES: &[&str] =
    &[".doctrack", ".doctrack/", "/.doctrack", "/.doctrack/"];

/// Destination ignore file for local doctrack rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum IgnoreTarget {
    /// `<root>/.gitignore` (tracked in the repository).
    Gitignore,
    /// `<git-dir>/info/exclude` (per-clone, unversioned).
    Exclude,
}

impl IgnoreTarget {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Gitignore => "gitignore",
            Self::Exclude => "exclude",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Gitignore => ".gitignore",
            Self::Exclude => ".git/info/exclude",
        }
    }

    /// Resolve the target file on disk for `root`.
    pub fn resolve_path(self, root: &Path) -> Result<PathBuf> {
        match self {
            Self::Gitignore => Ok(root.join(".gitignore")),
            Self::Exclude => resolve_git_exclude_path(root).ok_or_else(|| {
                anyhow::anyhow!(
                    "`--exclude` requires a git repository (no `.git` found at {})",
                    root.display()
                )
            }),
        }
    }
}

/// Find `<git-dir>/info/exclude` using `git rev-parse --git-path info/exclude`,
/// falling back to `dt_index::gitignore::git_exclude_paths`.
pub fn resolve_git_exclude_path(root: &Path) -> Option<PathBuf> {
    let out = Command::new("git")
        .args(["rev-parse", "--git-path", "info/exclude"])
        .current_dir(root)
        .output()
        .ok();
    if let Some(o) = out
        && o.status.success()
    {
        let raw = String::from_utf8_lossy(&o.stdout);
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            let p = PathBuf::from(trimmed);
            return Some(if p.is_absolute() { p } else { root.join(p) });
        }
    }
    git_exclude_paths(root).into_iter().next()
}

/// Detect which ignore file currently holds a `# doctrack:start` block or
/// ignores `.doctrack/` (preferring `Exclude` if active there, else `Gitignore`).
pub fn detect_active_target(root: &Path) -> Option<IgnoreTarget> {
    if let Some(exclude) = resolve_git_exclude_path(root)
        && let Ok(raw) = std::fs::read_to_string(&exclude)
        && (has_managed_block(&raw) || GitIgnore::parse(&raw).is_dir_ignored(".doctrack"))
    {
        return Some(IgnoreTarget::Exclude);
    }
    let gitignore = root.join(".gitignore");
    if let Ok(raw) = std::fs::read_to_string(&gitignore)
        && (has_managed_block(&raw) || GitIgnore::parse(&raw).is_dir_ignored(".doctrack"))
    {
        return Some(IgnoreTarget::Gitignore);
    }
    None
}

pub fn has_managed_block(text: &str) -> bool {
    let mut saw_start = false;
    for line in text.lines() {
        let t = line.trim();
        if t == IGNORE_MARKER_START {
            saw_start = true;
        } else if saw_start && t == IGNORE_MARKER_END {
            return true;
        }
    }
    false
}

fn same_ignore_entry(a: &str, b: &str) -> bool {
    fn norm(s: &str) -> &str {
        s.trim().trim_start_matches('/').trim_end_matches('/')
    }
    norm(a) == norm(b)
}

/// Upsert `entries` into the `# doctrack:start` ... `# doctrack:end` block of
/// `target` for `root`, preserving existing entries inside the block and all
/// unrelated lines outside it. Returns `(resolved_path, changed)`.
pub fn upsert_target_entries(
    root: &Path,
    target: IgnoreTarget,
    entries: &[&str],
) -> Result<(PathBuf, bool)> {
    let path = target.resolve_path(root)?;
    let changed = upsert_file_entries(&path, entries)?;
    Ok((path, changed))
}

/// Upsert `entries` into the managed block in `path`.
pub fn upsert_file_entries(path: &Path, entries: &[&str]) -> Result<bool> {
    let existing = std::fs::read_to_string(path).unwrap_or_default();
    let next = render_upserted(&existing, entries)?;
    if next == existing {
        return Ok(false);
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("creating {}", parent.display()))?;
    }
    std::fs::write(path, next).with_context(|| format!("writing {}", path.display()))?;
    Ok(true)
}

fn render_upserted(existing: &str, entries: &[&str]) -> Result<String> {
    let absorb_bare_vault = entries.iter().any(|e| same_ignore_entry(e, "/.doctrack/"));
    let lines: Vec<&str> = existing.lines().collect();

    let start_idx = lines.iter().position(|l| l.trim() == IGNORE_MARKER_START);
    let end_idx = lines.iter().position(|l| l.trim() == IGNORE_MARKER_END);

    match (start_idx, end_idx) {
        (Some(s), Some(e)) if s < e => {
            let mut block_entries: Vec<String> = lines[s + 1..e]
                .iter()
                .map(|l| l.trim())
                .filter(|l| !l.is_empty())
                .map(str::to_string)
                .collect();
            for &entry in entries {
                if !block_entries
                    .iter()
                    .any(|cur| same_ignore_entry(cur, entry))
                {
                    block_entries.push(entry.to_string());
                }
            }

            let mut out_lines: Vec<String> = Vec::new();
            for &l in &lines[..s] {
                if absorb_bare_vault && BARE_VAULT_IGNORE_LINES.contains(&l.trim()) {
                    continue;
                }
                out_lines.push(l.to_string());
            }
            out_lines.push(IGNORE_MARKER_START.to_string());
            out_lines.extend(block_entries);
            out_lines.push(IGNORE_MARKER_END.to_string());
            for &l in &lines[e + 1..] {
                if absorb_bare_vault && BARE_VAULT_IGNORE_LINES.contains(&l.trim()) {
                    continue;
                }
                out_lines.push(l.to_string());
            }
            Ok(join_lines(&out_lines))
        }
        (None, None) => {
            let mut out_lines: Vec<String> = lines
                .into_iter()
                .filter(|l| !(absorb_bare_vault && BARE_VAULT_IGNORE_LINES.contains(&l.trim())))
                .map(str::to_string)
                .collect();
            while out_lines.last().is_some_and(|l| l.trim().is_empty()) {
                out_lines.pop();
            }
            if !out_lines.is_empty() {
                out_lines.push(String::new());
            }
            out_lines.push(IGNORE_MARKER_START.to_string());
            for &entry in entries {
                out_lines.push(entry.to_string());
            }
            out_lines.push(IGNORE_MARKER_END.to_string());
            Ok(join_lines(&out_lines))
        }
        _ => bail!(
            "unbalanced `{IGNORE_MARKER_START}` / `{IGNORE_MARKER_END}` markers in ignore file"
        ),
    }
}

/// Remove the managed `# doctrack:start` ... `# doctrack:end` block and any
/// bare `.doctrack` ignore lines from `path`. If `remove_if_empty` is true and
/// the resulting file has no non-whitespace lines left, delete `path`.
pub fn remove_file_ignores(path: &Path, remove_if_empty: bool) -> Result<bool> {
    let Ok(existing) = std::fs::read_to_string(path) else {
        return Ok(false);
    };
    let next = render_removed(&existing)?;
    if next == existing {
        return Ok(false);
    }
    if remove_if_empty && next.trim().is_empty() {
        std::fs::remove_file(path).with_context(|| format!("removing {}", path.display()))?;
    } else {
        std::fs::write(path, next).with_context(|| format!("writing {}", path.display()))?;
    }
    Ok(true)
}

fn render_removed(existing: &str) -> Result<String> {
    let lines: Vec<&str> = existing.lines().collect();
    let start_idx = lines.iter().position(|l| l.trim() == IGNORE_MARKER_START);
    let end_idx = lines.iter().position(|l| l.trim() == IGNORE_MARKER_END);

    let without_block: Vec<&str> = match (start_idx, end_idx) {
        (Some(s), Some(e)) if s < e => {
            let mut before = lines[..s].to_vec();
            let after = &lines[e + 1..];
            // Drop the separator blank line added before the managed block when
            // the block sat at EOF or already has a blank line right after it.
            if before.last().is_some_and(|l| l.trim().is_empty())
                && (after.is_empty() || after.first().is_some_and(|l| l.trim().is_empty()))
            {
                before.pop();
            }
            before.extend_from_slice(after);
            before
        }
        (None, None) => lines,
        _ => bail!(
            "unbalanced `{IGNORE_MARKER_START}` / `{IGNORE_MARKER_END}` markers in ignore file"
        ),
    };

    let kept: Vec<String> = without_block
        .into_iter()
        .filter(|l| !BARE_VAULT_IGNORE_LINES.contains(&l.trim()))
        .map(str::to_string)
        .collect();
    Ok(join_lines(&kept))
}

fn join_lines(lines: &[String]) -> String {
    if lines.is_empty() {
        String::new()
    } else {
        format!("{}\n", lines.join("\n"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upsert_and_remove_round_trip_cleanly() {
        let original = "target/\nnode_modules/\n";
        let with_skills = render_upserted(original, SKILL_IGNORE_ENTRIES).unwrap();
        assert!(with_skills.contains("# doctrack:start\n/.agents/skills/doctrack/"));
        assert!(!with_skills.contains("/.doctrack/"));

        // Expanding to full local mode preserves existing entries and adds /.doctrack/.
        let with_local = render_upserted(&with_skills, LOCAL_MODE_IGNORE_ENTRIES).unwrap();
        assert!(with_local.contains("/.doctrack/"));
        assert!(with_local.contains("/.agents/skills/doctrack/"));
        assert_eq!(
            render_upserted(&with_local, LOCAL_MODE_IGNORE_ENTRIES).unwrap(),
            with_local,
            "idempotent"
        );

        // Removing restores the exact original text.
        let restored = render_removed(&with_local).unwrap();
        assert_eq!(restored, original);
    }

    #[test]
    fn absorbs_bare_doctrack_line_and_handles_empty_input() {
        let bare = "target/\n/.doctrack/\n";
        let upserted = render_upserted(bare, LOCAL_MODE_IGNORE_ENTRIES).unwrap();
        assert_eq!(upserted.matches(".doctrack").count(), 1);
        assert_eq!(render_removed(&upserted).unwrap(), "target/\n");

        let from_empty = render_upserted("", LOCAL_MODE_IGNORE_ENTRIES).unwrap();
        assert!(from_empty.starts_with("# doctrack:start\n"));
        assert_eq!(render_removed(&from_empty).unwrap(), "");
    }
}
