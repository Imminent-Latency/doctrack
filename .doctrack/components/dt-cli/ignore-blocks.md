---
feature: "[[features/dt-cli]]"
type: component
files:
  - crates/dt-cli/src/ignore.rs
last_updated: "2026-12-21"
status: active
tags:
  - doctrack/type/component
  - doctrack/status/active
  - doctrack/audience/agent
used_by:
  - "[[components/dt-cli/vault-modes|Vault Modes]]"
  - "[[components/dt-cli/install-skill|Skill Installer and Release Distribution]]"
  - "[[components/dt-cli/hooks-and-migrate|Hooks and Migrate]]"
depends_on:
  - "[[components/dt-index/index-store|Index Store]]"
aliases:
  - "Ignore Blocks"
summary: "Manages idempotent `# doctrack:start` and `# doctrack:end` blocks in `.gitignore` and `.git/info/exclude` for local vaults, project skills, and local hook configs."
---
# Ignore Blocks

> [!abstract] At a glance
> `ignore.rs` writes, updates, detects, and removes `# doctrack:start` and `# doctrack:end` blocks in `.gitignore` and `.git/info/exclude` so `local` vaults, installed project skills, and local hook files stay out of `git status`.

## Targets and entries

`IgnoreTarget` names the two destinations:

| Target | Path | Purpose |
|---|---|---|
| `Gitignore` | `<root>/.gitignore` | Tracked repository ignore rules for optional local doctrack usage. |
| `Exclude` | `<git-dir>/info/exclude` | Unversioned per-clone ignore rules with zero repository diff. |

`resolve_git_exclude_path` runs `git rev-parse --git-path info/exclude` and falls back to `git_exclude_paths` from [[components/dt-index/index-store|Index Store]]. `detect_active_target` checks `.git/info/exclude` first and `.gitignore` second for an existing managed block or `.doctrack/` rule.

`SKILL_IGNORE_ENTRIES` covers `/.agents/skills/doctrack/`, `/.claude/skills/doctrack`, and `/.claude/settings.local.json`. `LOCAL_MODE_IGNORE_ENTRIES` prepends `/.doctrack/`.

## Upsert and removal

`upsert_file_entries` and `upsert_target_entries` merge new paths into an existing `# doctrack:start` block without duplicating normalized paths, absorb stray `BARE_VAULT_IGNORE_LINES` when `/.doctrack/` is added, and preserve unrelated lines outside the markers. `remove_file_ignores` strips the marker block, collapses the blank separator line added before it, removes bare `.doctrack` ignore lines, and deletes the file when `remove_if_empty` is true and no content remains.

## Key symbols

| Symbol | Role |
|---|---|
| `IgnoreTarget` | Destination selector (`Gitignore` or `Exclude`) and path resolution. |
| `detect_active_target`, `resolve_git_exclude_path`, `has_managed_block` | Active target lookup across `.git/info/exclude` and `.gitignore`. |
| `upsert_target_entries`, `upsert_file_entries` | Idempotent marker-block insertion and expansion. |
| `remove_file_ignores` | Marker-block and bare `.doctrack` line removal. |
| `SKILL_IGNORE_ENTRIES`, `LOCAL_MODE_IGNORE_ENTRIES`, `BARE_VAULT_IGNORE_LINES`, `IGNORE_MARKER_START`, `IGNORE_MARKER_END` | Managed block constants. |
