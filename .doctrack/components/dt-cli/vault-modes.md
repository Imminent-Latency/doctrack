---
feature: "[[features/dt-cli]]"
type: component
files:
  - crates/dt-cli/src/mode.rs
  - crates/dt-cli/tests/vault_modes.rs
last_updated: "2026-12-22"
status: active
tags:
  - doctrack/type/component
  - doctrack/status/active
  - doctrack/audience/agent
used_by:
  - "[[components/dt-cli/cli-entrypoint|CLI Entrypoint]]"
depends_on:
  - "[[components/dt-index/vault-location|Vault Location]]"
  - "[[components/dt-cli/hooks-and-migrate|Hooks and Migrate]]"
  - "[[components/dt-cli/ignore-blocks|Ignore Blocks]]"
implements:
  - "[[interfaces/cli-surface|CLI Surface]]"
aliases:
  - "Vault Modes"
summary: "Creates vaults in `shared`, `local`, or `personal` mode and transitions among all three with SHA-256 verification and managed gitignore blocks."
---
# Vault Modes

> [!abstract] At a glance
> `mode.rs` creates a vault in `shared`, `local`, or `personal` mode and switches among all three. Directory moves copy every file, compare SHA-256 hashes, update managed ignore blocks via [[components/dt-cli/ignore-blocks|Ignore Blocks]], stage git changes, and never commit.

## Commands

```text
doctrack init [--mode shared|local|personal] [--gitignore|--exclude]
doctrack mode [shared|local|personal] [--gitignore|--exclude] [--keep-shared]
doctrack vault path
```

`init` without `--mode` defaults to `local` when `--gitignore` or `--exclude` is given, asks on a terminal, and picks `shared` otherwise. `mode` with no argument reports the current mode. `vault path` prints the folder and exits 1 when it does not exist.

## Init

`init_with_options` leaves an existing vault alone. `Shared` creates `.doctrack/` with `VAULT_GITIGNORE`, clears stale `.doctrack/` ignore entries, and calls `hooks::install_shared_git_hooks` in a git repo. `Local` writes `LOCAL_MODE_IGNORE_ENTRIES` to `.gitignore` (default) or `.git/info/exclude` (`--exclude`) and creates `.doctrack/` without git commit hooks. `Personal` creates the folder from `personal_vault_dir`, registers it, and writes ignore entries only when `--gitignore` or `--exclude` is passed. All three write `doctrack.toml` with the current rules version (see [[components/dt-cli/reconcile|Reconcile]]) and write `_views.base` (`VIEWS_BASE`) if it does not exist yet.

## Going local

`shared_to_local` refuses when `other_authors` finds teammate commits on `.doctrack/` and recommends `doctrack mode personal --keep-shared`. Otherwise it runs `git rm -r --cached .doctrack` while keeping `.doctrack/` on disk, calls `hooks::remove_git_hooks`, and writes `LOCAL_MODE_IGNORE_ENTRIES` to `.gitignore` (staged) or `.git/info/exclude`. `personal_to_local` verifies the copy into `.doctrack/`, unregisters and deletes the personal folder, and applies the ignore target. `switch_local_ignore_target` moves an existing `local` vault's ignore block between `.gitignore` and `.git/info/exclude`.

## Going personal

`shared_to_personal` and `local_to_personal` copy with `copy_verified` (skipping `.cache/` and `.repo.json`) and register the personal folder. When `--keep-shared` is set or `other_authors` is non-empty on a shared vault, `.doctrack/` and its hooks stay and a warning notes that the copies will drift. Otherwise `.doctrack/` is removed from git and disk, git hooks are removed, any `.gitignore` block is cleaned unless `--gitignore` was requested, and `/.doctrack/` (or `LOCAL_MODE_IGNORE_ENTRIES` with `--exclude`) is written to `.git/info/exclude`.

## Going shared

`local_to_shared` and `personal_to_shared` validate the vault (warning on errors), ensure `.doctrack/.gitignore` exists, remove doctrack ignore blocks from `.gitignore` and `.git/info/exclude`, install shared git hooks, and stage `.doctrack/`.

## Refusals

| Case | Result |
|---|---|
| `DOCTRACK_VAULT` is set | `mode` refuses to switch |
| `.doctrack/` exists on `personal -> shared` or `personal -> local` | Refuses rather than overwriting an existing vault |
| Teammates committed to `.doctrack/` on `shared -> local` | Refuses and points to `doctrack mode personal --keep-shared` |
| A copied file's hash differs | Fails before anything is removed |

## Tests

`tests/vault_modes.rs` runs real git repos with `DOCTRACK_DATA_DIR` set to a temp folder through `common::Repo`. It covers the round trip with hash equality, staging, hooks and the exclude file, personal mode never staging vault files, `init` in each mode, keeping a vault other people write to, `--keep-shared`, the `DOCTRACK_VAULT` refusal, `vault path` exit codes, and moving a vault with errors. The eval runs the same round trip on cue2code with `--mode-round-trip`, see [[features/vault-regression-eval|Vault Regression Eval]].

## Key symbols

| Symbol | Role |
|---|---|
| `init`, `init_with_options`, `InitReport`, `format_init` | `doctrack init` |
| `set_mode`, `set_mode_with_options`, `current`, `ModeReport`, `format_mode` | `doctrack mode` |
| `vault_path` in `crates/dt-cli/src/mode.rs`, `VaultPathReport`, `format_vault_path` | `doctrack vault path` |
| `copy_verified`, `file_hashes` | Copy and hash check |
| `other_authors` | Finds other people who committed to the shared vault |
