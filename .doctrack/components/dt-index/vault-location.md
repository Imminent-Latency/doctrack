---
feature: "[[features/dt-index]]"
type: component
files:
  - crates/dt-index/src/vault_location.rs
last_updated: "2026-12-21"
status: active
tags:
  - doctrack/type/component
  - doctrack/status/active
  - doctrack/audience/agent
used_by:
  - "[[components/dt-cli/vault-modes|Vault Modes]]"
  - "[[components/dt-cli/commands|CLI Commands]]"
  - "[[components/dt-cli/resolve-conflicts|Resolve Conflicts]]"
  - "[[components/dt-lsp/lsp-server|LSP Server]]"
aliases:
  - "Vault Location"
summary: "Finds the vault folder and mode (`shared`, `local`, or `personal`) for a project from `DOCTRACK_VAULT`, `vaults.json`, `.gitignore`, and `.git/info/exclude`."
---
# Vault Location

> [!abstract] At a glance
> `vault_location.rs` answers where a project's vault is. Every command that reads the vault calls `vault_root`, so a personal vault outside the repo works the same as `.doctrack/`.

## Lookup order

`locate` checks three places and reports which one it used as `Source`:

| Order | Source | Where |
|---|---|---|
| 1 | `Env` | `DOCTRACK_VAULT`, joined to the root when relative |
| 2 | `Config` | The mapping for this repo in `vaults.json` |
| 3 | `Repo` | `.doctrack/` in the root |

The mode is `Personal` when the resolved path differs from `<root>/.doctrack/`. When the resolved path is `<root>/.doctrack/`, `locate` checks `GitIgnore::load(root).is_dir_ignored(".doctrack")`: an ignored `.doctrack/` directory reports `Mode::Local`, and an unignored one reports `Mode::Shared`. `Mode::is_uncommitted` returns true for `Local` and `Personal`.

## Data folder

`data_dir` uses `DOCTRACK_DATA_DIR`, then `XDG_DATA_HOME/doctrack`, then `APPDATA\doctrack` on Windows, `~/Library/Application Support/doctrack` on macOS and `~/.local/share/doctrack` elsewhere. `personal_vault_dir` is `vaults/<repo name>-<first 8 hex of the path's SHA-256>` inside it. `vaults.json` maps each canonical repo path to its vault. `register` adds a mapping and writes `.repo.json` into the vault, and `unregister` removes it.

## What still reads `.doctrack/` directly

Git hooks, the merge driver, `.gitattributes` and the code-walk skip lists name `.doctrack/` on purpose: they only apply to a shared vault. The git hooks also set `DOCTRACK_VAULT` to the repo's `.doctrack/` so they never check a personal copy.

## Key symbols

| Symbol | Role |
|---|---|
| `locate`, `VaultLocation`, `Source` | Lookup |
| `vault_root` | The folder every command reads |
| `Mode` | `Shared`, `Local`, or `Personal` (`parse`, `as_str`, `is_uncommitted`) |
| `data_dir`, `personal_vault_dir` | Where personal vaults live |
| `register`, `unregister` | The `vaults.json` mapping |
