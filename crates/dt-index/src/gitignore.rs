//! A small `.gitignore` matcher, enough to tell when a note names a file that
//! git never tracks (build output, local eval results, installed packages) or
//! when `.doctrack/` itself is ignored in local mode.
//!
//! It reads the project's root `.gitignore` and `info/exclude` (including
//! linked git worktrees where `.git` is a `gitdir:` file). Nested `.gitignore`
//! files are not read. Rules follow git's basics: `#` comments, `!` negation
//! (last match wins), a trailing `/` for directories, a leading or inner `/`
//! to anchor at the root, and `*`, `?`, `**` globs.

use std::path::{Path, PathBuf};

use globset::{Glob, GlobMatcher};

struct Rule {
    matcher: GlobMatcher,
    negate: bool,
    dir_only: bool,
}

/// Candidate `info/exclude` files for `root`, handling both normal `.git/`
/// directories and linked worktrees where `.git` is a `gitdir:` pointer file.
pub fn git_exclude_paths(root: &Path) -> Vec<PathBuf> {
    let dot_git = root.join(".git");
    if dot_git.is_dir() {
        return vec![dot_git.join("info").join("exclude")];
    }
    if !dot_git.is_file() {
        return Vec::new();
    }
    let Ok(raw) = std::fs::read_to_string(&dot_git) else {
        return Vec::new();
    };
    let Some(gitdir_raw) = raw.lines().find_map(|l| l.trim().strip_prefix("gitdir:")) else {
        return Vec::new();
    };
    let gitdir_str = gitdir_raw.trim();
    if gitdir_str.is_empty() {
        return Vec::new();
    }
    let git_dir = if Path::new(gitdir_str).is_absolute() {
        PathBuf::from(gitdir_str)
    } else {
        root.join(gitdir_str)
    };
    let mut paths = Vec::new();
    if let Ok(common_raw) = std::fs::read_to_string(git_dir.join("commondir")) {
        let common_str = common_raw.trim();
        if !common_str.is_empty() {
            let common_dir = if Path::new(common_str).is_absolute() {
                PathBuf::from(common_str)
            } else {
                git_dir.join(common_str)
            };
            paths.push(common_dir.join("info").join("exclude"));
        }
    }
    let wt_exclude = git_dir.join("info").join("exclude");
    let already = paths
        .iter()
        .any(|p| match (p.canonicalize(), wt_exclude.canonicalize()) {
            (Ok(a), Ok(b)) => a == b,
            _ => p == &wt_exclude,
        });
    if !already {
        paths.push(wt_exclude);
    }
    paths
}

/// Ignore rules from a project's root `.gitignore` and git `info/exclude`.
#[derive(Default)]
pub struct GitIgnore {
    rules: Vec<Rule>,
}

impl GitIgnore {
    /// Load the rules for the project at `root`. Missing files mean no rules.
    pub fn load(root: &Path) -> Self {
        let mut text = String::new();
        if let Ok(s) = std::fs::read_to_string(root.join(".gitignore")) {
            text.push_str(&s);
            text.push('\n');
        }
        for exclude in git_exclude_paths(root) {
            if let Ok(s) = std::fs::read_to_string(exclude) {
                text.push_str(&s);
                text.push('\n');
            }
        }
        Self::parse(&text)
    }

    /// Build rules from `.gitignore` text.
    pub fn parse(text: &str) -> Self {
        let mut rules = Vec::new();
        for raw in text.lines() {
            let line = raw.trim_end();
            if line.trim().is_empty() || line.starts_with('#') {
                continue;
            }
            let (negate, line) = match line.strip_prefix('!') {
                Some(rest) => (true, rest),
                None => (false, line),
            };
            let dir_only = line.ends_with('/');
            let pat = line.trim_end_matches('/');
            if pat.is_empty() {
                continue;
            }
            let anchored = pat.contains('/');
            let pat = pat.trim_start_matches('/');
            let glob = if anchored {
                pat.to_string()
            } else {
                format!("**/{pat}")
            };
            let Ok(g) = globset::GlobBuilder::new(&glob)
                .literal_separator(true)
                .build()
                .or_else(|_| Glob::new(&glob))
            else {
                continue;
            };
            rules.push(Rule {
                matcher: g.compile_matcher(),
                negate,
                dir_only,
            });
        }
        Self { rules }
    }

    /// True when git would ignore `rel` (a root-relative path with `/`
    /// separators), either directly or because a parent directory is ignored.
    /// A trailing `/` marks `rel` itself as a directory.
    pub fn is_ignored(&self, rel: &str) -> bool {
        if rel.ends_with('/') {
            return self.is_dir_ignored(rel);
        }
        let rel = rel.trim_start_matches("./").trim_start_matches('/');
        if rel.is_empty() || self.rules.is_empty() {
            return false;
        }
        // Check each parent directory first, then the path itself, the way
        // git walks a tree: an ignored directory hides everything under it.
        let parts: Vec<&str> = rel.split('/').collect();
        for end in 1..=parts.len() {
            let candidate = parts[..end].join("/");
            let is_dir = end < parts.len();
            if self.decide(&candidate, is_dir) == Some(true) {
                return true;
            }
        }
        false
    }

    /// True when git would ignore the directory at `rel` (root-relative).
    pub fn is_dir_ignored(&self, rel: &str) -> bool {
        let rel = rel
            .trim_start_matches("./")
            .trim_start_matches('/')
            .trim_end_matches('/');
        if rel.is_empty() || self.rules.is_empty() {
            return false;
        }
        let parts: Vec<&str> = rel.split('/').collect();
        for end in 1..=parts.len() {
            let candidate = parts[..end].join("/");
            if self.decide(&candidate, true) == Some(true) {
                return true;
            }
        }
        false
    }

    fn decide(&self, path: &str, is_dir: bool) -> Option<bool> {
        let mut verdict = None;
        for rule in &self.rules {
            if rule.dir_only && !is_dir {
                continue;
            }
            if rule.matcher.is_match(path) {
                verdict = Some(!rule.negate);
            }
        }
        verdict
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_common_rules() {
        let gi = GitIgnore::parse(
            "node_modules/\n.local/\n/public/runtimes/\npublic/java/*.jar\n*.tsbuildinfo\nspikes/*/results/\n!keep.tsbuildinfo\n# c\n",
        );
        assert!(gi.is_ignored("node_modules/next/dist/x.js"));
        assert!(gi.is_ignored("packages/a/node_modules/b.js"));
        assert!(gi.is_ignored(".local/evals/run/report.json"));
        assert!(gi.is_ignored("public/runtimes/java/lsp-worker.js"));
        assert!(gi.is_ignored("public/java/a.jar"));
        assert!(!gi.is_ignored("public/java/worker.js"));
        assert!(gi.is_ignored("app/x.tsbuildinfo"));
        assert!(!gi.is_ignored("keep.tsbuildinfo"));
        assert!(gi.is_ignored("spikes/leetcode/results/a.json"));
        assert!(!gi.is_ignored("lib/store.ts"));
        assert!(!gi.is_ignored("local/file.ts"));
    }

    #[test]
    fn dir_ignored_and_worktree_exclude() {
        for rule in [".doctrack", ".doctrack/", "/.doctrack", "/.doctrack/"] {
            let gi = GitIgnore::parse(rule);
            assert!(gi.is_dir_ignored(".doctrack"), "{rule}");
            assert!(gi.is_ignored(".doctrack/"), "{rule}");
            assert!(gi.is_ignored(".doctrack/_project.md"), "{rule}");
        }
        let unignored = GitIgnore::parse("/.doctrack/\n!/.doctrack/\n");
        assert!(!unignored.is_dir_ignored(".doctrack"));

        let base = std::env::temp_dir().join(format!(
            "doctrack-gitignore-wt-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        let main_git = base.join("main-git");
        let wt_git = main_git.join("worktrees").join("feat");
        let wt_root = base.join("feat-checkout");
        std::fs::create_dir_all(main_git.join("info")).unwrap();
        std::fs::create_dir_all(&wt_git).unwrap();
        std::fs::create_dir_all(&wt_root).unwrap();
        std::fs::write(main_git.join("info").join("exclude"), "/.doctrack/\n").unwrap();
        std::fs::write(wt_git.join("commondir"), "../..\n").unwrap();
        std::fs::write(
            wt_root.join(".git"),
            format!("gitdir: {}\n", wt_git.display()),
        )
        .unwrap();

        let loaded = GitIgnore::load(&wt_root);
        assert!(loaded.is_dir_ignored(".doctrack"));
        let _ = std::fs::remove_dir_all(&base);
    }
}
