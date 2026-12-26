//! Safe destination file conflict resolution (never silently overwrites).

/// User-configured or per-transfer policy for handling existing destination files.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ConflictPolicy {
    /// Ask the user before deciding (safest interactive default).
    Prompt,
    /// Keep both files by appending a numeric suffix such as `file (1).ext`.
    #[default]
    KeepBoth,
    /// Skip the incoming file and leave the existing file intact.
    Skip,
    /// Replace the existing file (only when explicitly chosen by the user).
    Overwrite,
    /// Use an explicit replacement name supplied by the user.
    Rename,
}

/// Resolution result for a conflict check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConflictDecision {
    /// Write directly to the requested filename (no conflict or explicit overwrite).
    Write {
        /// Final filename segment.
        file_name: String,
        /// True only if the user explicitly allowed replacing an existing file.
        overwrite_existing: bool,
    },
    /// Do not write the incoming file.
    Skip,
    /// Pause transfer and ask the user for a decision.
    NeedsUserPrompt,
}

/// Resolved destination filename returned by [`resolve_conflict`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedPath {
    /// Original incoming filename.
    pub original_name: String,
    /// Resulting decision.
    pub decision: ConflictDecision,
}

/// Splits a filename into `(stem, extension_with_dot)` while preserving dotfiles like `.gitignore`.
fn split_stem_ext(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(idx) if idx > 0 => (&name[..idx], &name[idx..]),
        _ => (name, ""),
    }
}

/// Computes a non-colliding name using `stem (n).ext`, up to `max_attempts`.
#[must_use]
pub fn suggest_keep_both_name(
    original: &str,
    exists: impl Fn(&str) -> bool,
    max_attempts: u32,
) -> Option<String> {
    if !exists(original) {
        return Some(original.to_owned());
    }
    let (stem, ext) = split_stem_ext(original);
    for n in 1..=max_attempts {
        let candidate = format!("{stem} ({n}){ext}");
        if !exists(&candidate) {
            return Some(candidate);
        }
    }
    None
}

/// Resolves a destination filename conflict according to `policy`.
/// Never overwrites unless `policy == ConflictPolicy::Overwrite`.
#[must_use]
pub fn resolve_conflict(
    original: &str,
    policy: ConflictPolicy,
    explicit_rename: Option<&str>,
    exists: impl Fn(&str) -> bool,
) -> ResolvedPath {
    if !exists(original) {
        return ResolvedPath {
            original_name: original.to_owned(),
            decision: ConflictDecision::Write {
                file_name: original.to_owned(),
                overwrite_existing: false,
            },
        };
    }

    let decision = match policy {
        ConflictPolicy::Prompt => ConflictDecision::NeedsUserPrompt,
        ConflictPolicy::Skip => ConflictDecision::Skip,
        ConflictPolicy::Overwrite => ConflictDecision::Write {
            file_name: original.to_owned(),
            overwrite_existing: true,
        },
        ConflictPolicy::Rename => match explicit_rename {
            Some(new_name) if !new_name.is_empty() && !exists(new_name) => {
                ConflictDecision::Write {
                    file_name: new_name.to_owned(),
                    overwrite_existing: false,
                }
            }
            _ => ConflictDecision::NeedsUserPrompt,
        },
        ConflictPolicy::KeepBoth => match suggest_keep_both_name(original, exists, 9999) {
            Some(name) => ConflictDecision::Write {
                file_name: name,
                overwrite_existing: false,
            },
            None => ConflictDecision::NeedsUserPrompt,
        },
    };

    ResolvedPath {
        original_name: original.to_owned(),
        decision,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keep_both_appends_counter() {
        let existing = ["report.pdf", "report (1).pdf"];
        let res = resolve_conflict("report.pdf", ConflictPolicy::KeepBoth, None, |n| {
            existing.contains(&n)
        });
        assert_eq!(
            res.decision,
            ConflictDecision::Write {
                file_name: "report (2).pdf".to_owned(),
                overwrite_existing: false,
            }
        );
    }

    #[test]
    fn never_overwrites_by_default() {
        let res = resolve_conflict("a.bin", ConflictPolicy::default(), None, |_| true);
        assert_ne!(
            res.decision,
            ConflictDecision::Write {
                file_name: "a.bin".to_owned(),
                overwrite_existing: true,
            }
        );
    }

    #[test]
    fn dotfiles_keep_stem_intact() {
        let name = suggest_keep_both_name(".env", |n| n == ".env", 10);
        assert_eq!(name, Some(".env (1)".to_owned()));
    }
}
