use anyhow::Result;
use git2::{Repository, StatusOptions, DiffOptions, Sort};
use std::path::Path;
use tracing::{debug, info};
use serde::{Deserialize, Serialize};

pub struct GitManager;

impl GitManager {
    pub fn new() -> Self {
        Self
    }

    pub fn open_repo(&self, path: &Path) -> Result<Repository> {
        Repository::discover(path).map_err(Into::into)
    }

    pub fn get_status(&self, path: &Path) -> Result<Vec<GitStatusEntry>> {
        let repo = self.open_repo(path)?;
        let mut opts = StatusOptions::new();
        opts.include_untracked(true)
            .include_ignored(false)
            .include_unmodified(false)
            .recurse_untracked_dirs(true);

        let statuses = repo.statuses(Some(&mut opts))?;
        let mut entries = Vec::new();

        for entry in statuses.iter() {
            let path = entry.path().unwrap_or("").to_string();
            let status = entry.status();
            let mut status_flags = Vec::new();

            if status.contains(git2::Status::INDEX_NEW) { status_flags.push("staged:new".to_string()); }
            if status.contains(git2::Status::INDEX_MODIFIED) { status_flags.push("staged:modified".to_string()); }
            if status.contains(git2::Status::INDEX_DELETED) { status_flags.push("staged:deleted".to_string()); }
            if status.contains(git2::Status::INDEX_RENAMED) { status_flags.push("staged:renamed".to_string()); }
            if status.contains(git2::Status::INDEX_TYPECHANGE) { status_flags.push("staged:typechange".to_string()); }
            if status.contains(git2::Status::WT_NEW) { status_flags.push("untracked".to_string()); }
            if status.contains(git2::Status::WT_MODIFIED) { status_flags.push("modified".to_string()); }
            if status.contains(git2::Status::WT_DELETED) { status_flags.push("deleted".to_string()); }
            if status.contains(git2::Status::WT_RENAMED) { status_flags.push("renamed".to_string()); }
            if status.contains(git2::Status::WT_TYPECHANGE) { status_flags.push("typechange".to_string()); }
            if status.contains(git2::Status::IGNORED) { status_flags.push("ignored".to_string()); }
            if status.contains(git2::Status::CONFLICTED) { status_flags.push("conflicted".to_string()); }

            entries.push(GitStatusEntry {
                path,
                status: status_flags.join(", "),
            });
        }

        Ok(entries)
    }

    pub fn get_diff(&self, path: &Path, staged: bool) -> Result<String> {
        let repo = self.open_repo(path)?;
        let head = repo.head()?.peel_to_tree()?;

        let mut opts = DiffOptions::new();
        if staged {
            let mut index = repo.index()?;
            let index_tree = repo.find_tree(index.write_tree()?)?;
            let diff = repo.diff_tree_to_tree(Some(&head), Some(&index_tree), Some(&mut opts))?;
            return self.format_diff(diff);
        } else {
            let diff = repo.diff_tree_to_workdir_with_index(Some(&head), Some(&mut opts))?;
            return self.format_diff(diff);
        }
    }

    fn format_diff(&self, diff: git2::Diff) -> Result<String> {
        let mut output = String::new();
        diff.print(git2::DiffFormat::Patch, |_delta, _hunk, line| {
            output.push_str(&format!("{}{}", 
                match line.origin() {
                    '+' => "+",
                    '-' => "-",
                    ' ' => " ",
                    _ => "?",
                },
                std::str::from_utf8(line.content()).unwrap_or("")
            ));
            true
        })?;
        Ok(output)
    }

    pub fn get_log(&self, path: &Path, limit: usize) -> Result<Vec<GitCommit>> {
        let repo = self.open_repo(path)?;
        let mut revwalk = repo.revwalk()?;
        revwalk.push_head()?;
        revwalk.set_sorting(Sort::TIME)?;

        let mut commits = Vec::new();
        for (_count, oid) in revwalk.take(limit).enumerate() {
            let oid = oid?;
            let commit = repo.find_commit(oid)?;
            commits.push(GitCommit {
                hash: oid.to_string(),
                short_hash: oid.to_string()[..8].to_string(),
                author: commit.author().name().unwrap_or("Unknown").to_string(),
                email: commit.author().email().unwrap_or("").to_string(),
                timestamp: commit.time().seconds(),
                message: commit.message().unwrap_or("").to_string(),
            });
        }

        Ok(commits)
    }

    pub fn commit(&self, path: &Path, message: &str, author_name: &str, author_email: &str) -> Result<String> {
        let repo = self.open_repo(path)?;
        let mut index = repo.index()?;
        index.add_all(["*"].iter(), git2::IndexAddOption::DEFAULT, None)?;
        index.write()?;

        let tree_id = index.write_tree()?;
        let tree = repo.find_tree(tree_id)?;

        let parent_commit = repo.head()?.peel_to_commit()?;
        let author = git2::Signature::new(author_name, author_email, &git2::Time::new(chrono::Utc::now().timestamp(), 0))?;
        let committer = author.clone();

        let commit_id = repo.commit(
            Some("HEAD"),
            &author,
            &committer,
            message,
            &tree,
            &[&parent_commit],
        )?;

        Ok(commit_id.to_string())
    }

    pub fn push(&self, path: &Path, remote: &str, branch: &str) -> Result<()> {
        let repo = self.open_repo(path)?;
        let mut remote = repo.find_remote(remote)?;
        remote.push(&[format!("refs/heads/{}:refs/heads/{}", branch, branch)], None)?;
        Ok(())
    }

    pub fn get_branches(&self, path: &Path) -> Result<Vec<GitBranch>> {
        let repo = self.open_repo(path)?;
        let branches = repo.branches(None)?;
        let mut result = Vec::new();

        for branch in branches {
            let (branch, branch_type) = branch?;
            let name = branch.name()?.unwrap_or("").to_string();
            let is_head = branch.is_head();
            let target = branch.get().target().map(|oid| oid.to_string());

            result.push(GitBranch {
                name,
                is_head,
                is_remote: branch_type == git2::BranchType::Remote,
                target,
            });
        }

        Ok(result)
    }

    pub fn get_remote_url(&self, path: &Path, remote: &str) -> Result<String> {
        let repo = self.open_repo(path)?;
        let remote = repo.find_remote(remote)?;
        Ok(remote.url().unwrap_or("").to_string())
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct GitStatusEntry {
    pub path: String,
    pub status: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct GitCommit {
    pub hash: String,
    pub short_hash: String,
    pub author: String,
    pub email: String,
    pub timestamp: i64,
    pub message: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct GitBranch {
    pub name: String,
    pub is_head: bool,
    pub is_remote: bool,
    pub target: Option<String>,
}