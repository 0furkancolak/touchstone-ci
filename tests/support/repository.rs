//! A throwaway git repository, shared by the unit tests and the end-to-end tests.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

static NEXT_ID: AtomicU32 = AtomicU32::new(0);

pub struct TestRepository {
    path: PathBuf,
}

impl TestRepository {
    /// Has the branch `main` with one commit.
    pub fn new() -> Self {
        let name =
            format!("touchstone-ci-test-{}-{}", std::process::id(), NEXT_ID.fetch_add(1, Ordering::Relaxed));
        let path = std::env::temp_dir().join(name);
        fs::create_dir(&path).unwrap();
        let repository = Self { path };
        repository.git(&["init", "--quiet", "--initial-branch=main"]);
        repository.commit("first");
        repository
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn write(&self, file: &str, content: &str) {
        fs::write(self.path.join(file), content).unwrap();
    }

    /// Commits all files and returns the commit id.
    pub fn commit(&self, subject: &str) -> String {
        self.git(&["add", "--all"]);
        self.git(&["commit", "--quiet", "--allow-empty", "--message", subject]);
        self.git(&["rev-parse", "HEAD"])
    }

    /// Adds a commit to `main` whose subject is stored byte for byte.
    pub fn commit_raw_subject(&self, subject: &[u8]) -> String {
        let (tree, parent) = (self.git(&["rev-parse", "main^{tree}"]), self.git(&["rev-parse", "main"]));
        let person = "Test <test@example.invalid> 1700000000 +0000";
        let mut object =
            format!("tree {tree}\nparent {parent}\nauthor {person}\ncommitter {person}\n\n").into_bytes();
        object.extend_from_slice(subject);
        fs::write(self.path.join(".git/raw-commit"), object).unwrap();
        let commit = self.git(&["hash-object", "-t", "commit", "-w", ".git/raw-commit"]);
        self.git(&["update-ref", "refs/heads/main", &commit]);
        commit
    }

    pub fn git(&self, arguments: &[&str]) -> String {
        let output = Command::new("git")
            .current_dir(&self.path)
            .args([
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.invalid",
                "-c",
                "commit.gpgSign=false",
            ])
            .args(arguments)
            .output()
            .unwrap();
        assert!(output.status.success(), "git {arguments:?}: {}", String::from_utf8_lossy(&output.stderr));
        String::from_utf8(output.stdout).unwrap().trim().to_owned()
    }
}

impl Drop for TestRepository {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}
