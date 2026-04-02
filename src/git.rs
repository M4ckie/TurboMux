use std::process::Command;

#[derive(Debug, Clone, Default)]
pub struct GitStatus {
    pub branch: String,
    pub added: usize,
    pub modified: usize,
    pub deleted: usize,
}

pub fn get_git_status() -> Option<GitStatus> {
    // Get branch name
    let branch_output = Command::new("git")
        .args(["rev-parse", "--abbrev-ref", "HEAD"])
        .output()
        .ok()?;

    if !branch_output.status.success() {
        return None;
    }

    let mut branch = String::from_utf8(branch_output.stdout).ok()?.trim().to_string();
    if branch.is_empty() {
        return None;
    }

    // Truncate to 20 chars if longer
    if branch.len() > 20 {
        branch.truncate(20);
    }

    // Get porcelain status
    let status_output = Command::new("git")
        .args(["status", "--porcelain"])
        .output()
        .ok()?;

    if !status_output.status.success() {
        return None;
    }

    let status_text = String::from_utf8(status_output.stdout).ok()?;

    let mut added = 0usize;
    let mut modified = 0usize;
    let mut deleted = 0usize;

    for line in status_text.lines() {
        if line.len() < 2 {
            continue;
        }
        // porcelain format: XY filename, where X is index status and Y is worktree status
        let xy = &line[..2];
        let x = &xy[..1];
        let y = &xy[1..2];

        // Added: untracked (??) or staged new file (A in index)
        if xy == "??" || x == "A" {
            added += 1;
        // Modified: M in index (x) or worktree (y)
        } else if x == "M" || y == "M" {
            modified += 1;
        // Deleted: D in index (x) or worktree (y)
        } else if x == "D" || y == "D" {
            deleted += 1;
        }
    }

    Some(GitStatus {
        branch,
        added,
        modified,
        deleted,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn git_status_default_produces_empty_values() {
        let gs = GitStatus::default();
        assert_eq!(gs.branch, "");
        assert_eq!(gs.added, 0);
        assert_eq!(gs.modified, 0);
        assert_eq!(gs.deleted, 0);
    }

    #[test]
    fn git_status_can_be_cloned() {
        let gs = GitStatus {
            branch: "main".to_string(),
            added: 1,
            modified: 2,
            deleted: 3,
        };
        let cloned = gs.clone();
        assert_eq!(cloned.branch, "main");
        assert_eq!(cloned.added, 1);
        assert_eq!(cloned.modified, 2);
        assert_eq!(cloned.deleted, 3);
    }

    #[test]
    fn git_status_debug_format() {
        let gs = GitStatus::default();
        let s = format!("{:?}", gs);
        assert!(s.contains("GitStatus"));
    }
}
