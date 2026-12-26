use super::*;
use crate::testing::{TestRepository, commit_id};

fn open(files: &TestRepository) -> Repository {
    Repository::open(files.path()).unwrap()
}

fn export(files: &TestRepository, commit: &CommitId) -> PathBuf {
    let scratch = files.path().join(".git/scratch");
    fs::create_dir(&scratch).unwrap();
    let target = scratch.join("source");
    open(files).export(commit, &target, &scratch.join("index"), &StopFlag::never()).unwrap();
    target
}

#[cfg(unix)]
fn is_executable(exported: &Path, name: &str) -> bool {
    use std::os::unix::fs::PermissionsExt;

    exported.join(name).metadata().unwrap().permissions().mode() & 0o100 != 0
}

#[cfg(windows)]
fn is_executable(exported: &Path, name: &str) -> bool {
    let modes = git_modes::GitModes::of(exported).unwrap();
    modes.get(&exported.join(name)) == Some(git_modes::SpecialMode::Executable)
}

/// With the settings that Git for Windows proposes to its users.
#[cfg(windows)]
#[test]
fn export_keeps_links_and_the_line_ends_of_linux() {
    let files = TestRepository::new();
    files.git(&["config", "core.autocrlf", "true"]);
    files.write("script.sh", "echo 1\necho 2\n");
    files.write("target", "script.sh");
    let object = files.git(&["hash-object", "-w", "target"]);
    files.git(&["add", "--all"]);
    files.git(&["update-index", "--add", "--cacheinfo", &format!("120000,{object},link")]);
    files.git(&["commit", "--quiet", "--message", "files"]);
    let commit = commit_id(&files.git(&["rev-parse", "HEAD"]));

    let target = export(&files, &commit);

    assert_eq!(fs::read_to_string(target.join("script.sh")).unwrap(), "echo 1\necho 2\n");
    assert_eq!(fs::read_to_string(target.join("link")).unwrap(), "script.sh");
    let modes = git_modes::GitModes::of(&target).unwrap();
    assert_eq!(modes.get(&target.join("link")), Some(git_modes::SpecialMode::Link));
}

#[test]
fn commit_ids_are_full_hexadecimal_ids() {
    for text in ["", "abc", "../../../../../../../../../../etc/passwdx", &"g".repeat(40), &"a".repeat(41)] {
        assert!(CommitId::try_from(text.to_owned()).is_err(), "{text}");
    }
    assert!(CommitId::try_from("a".repeat(64)).is_ok());
}

#[test]
fn rejects_a_directory_that_is_not_a_repository() {
    assert!(Repository::open(Path::new("/")).is_err());
}

#[test]
fn lists_new_commits_oldest_first() {
    let files = TestRepository::new();
    let seen = commit_id(&files.git(&["rev-parse", "HEAD"]));
    let second = commit_id(&files.commit("second"));
    let third = commit_id(&files.commit("third"));
    let repository = open(&files);
    assert_eq!(repository.branch_tip("main").unwrap(), Some(third.clone()));
    assert_eq!(repository.new_commits(&seen, &third).unwrap(), [second, third]);
}

#[test]
fn rewritten_history_gives_only_the_replacement() {
    let files = TestRepository::new();
    let seen = commit_id(&files.commit("draft"));
    files.git(&["commit", "--quiet", "--amend", "--allow-empty", "--message", "final"]);
    let amended = commit_id(&files.git(&["rev-parse", "HEAD"]));
    let repository = open(&files);
    assert_eq!(repository.new_commits(&seen, &amended).unwrap(), [amended]);
}

#[test]
fn subject_that_is_not_utf8_is_still_readable() {
    let files = TestRepository::new();
    let commit = commit_id(&files.commit_raw_subject(b"caf\xe9"));
    assert_eq!(open(&files).subject(&commit).unwrap(), "caf\u{fffd}");
}

#[test]
fn subject_ignores_the_configured_output_encoding() {
    let files = TestRepository::new();
    files.git(&["config", "i18n.logOutputEncoding", "ISO-8859-9"]);
    let commit = commit_id(&files.commit("Yazım yanlışı düzeltildi"));
    assert_eq!(open(&files).subject(&commit).unwrap(), "Yazım yanlışı düzeltildi");
}

#[test]
fn unknown_names_are_not_commits() {
    let files = TestRepository::new();
    let repository = open(&files);
    for revision in ["no-such-branch", "--all", ""] {
        assert_eq!(repository.find_commit(revision).unwrap(), None, "{revision}");
    }
    assert_eq!(repository.branch_tip("gone").unwrap(), None);
}

#[test]
fn export_has_the_commit_and_leaves_the_user_alone() {
    let files = TestRepository::new();
    files.write("file.txt", "committed");
    files.write("script.sh", "#!/bin/sh");
    files.write(".gitattributes", "file.txt export-ignore\n");
    files.git(&["add", "--all"]);
    files.git(&["update-index", "--chmod=+x", "script.sh"]);
    files.git(&["commit", "--quiet", "--message", "files"]);
    let commit = commit_id(&files.git(&["rev-parse", "HEAD"]));
    files.write("file.txt", "staged");
    files.git(&["add", "file.txt"]);
    files.write("file.txt", "edited");
    files.write("untracked.txt", "");
    let index_before = fs::read(files.path().join(".git/index")).unwrap();

    let target = export(&files, &commit);

    assert_eq!(fs::read_to_string(target.join("file.txt")).unwrap(), "committed");
    assert!(!target.join("untracked.txt").exists());
    assert!(is_executable(&target, "script.sh"), "the executable bit is kept");
    assert!(!is_executable(&target, "file.txt"));
    assert_eq!(fs::read_to_string(files.path().join("file.txt")).unwrap(), "edited");
    assert_eq!(fs::read(files.path().join(".git/index")).unwrap(), index_before);
}

#[test]
fn export_ignores_a_sparse_checkout() {
    let files = TestRepository::new();
    fs::create_dir(files.path().join("hidden")).unwrap();
    files.write("hidden/file.txt", "content");
    let commit = commit_id(&files.commit("nested"));
    files.git(&["sparse-checkout", "set", "elsewhere"]);
    assert!(!files.path().join("hidden/file.txt").exists());
    assert!(export(&files, &commit).join("hidden/file.txt").exists());
}

#[test]
fn changed_files_compare_with_the_first_parent() {
    let files = TestRepository::new();
    files.write("kept.txt", "1");
    let first = commit_id(&files.commit("first files"));
    files.git(&["checkout", "--quiet", "-b", "side"]);
    files.write("yeni dosya ğ.txt", "1");
    files.commit("on side");
    files.git(&["checkout", "--quiet", "main"]);
    files.commit("on main");
    files.git(&["merge", "--quiet", "--no-edit", "side"]);
    let merge = commit_id(&files.git(&["rev-parse", "HEAD"]));
    let repository = open(&files);
    assert_eq!(repository.changed_files(&first).unwrap(), ["kept.txt"]);
    assert_eq!(repository.changed_files(&merge).unwrap(), ["yeni dosya ğ.txt"]);
}

#[test]
fn first_commit_changes_all_its_files() {
    let files = TestRepository::new();
    files.write("a.txt", "1");
    files.git(&["checkout", "--quiet", "--orphan", "fresh"]);
    let root = commit_id(&files.commit("root"));
    assert_eq!(open(&files).changed_files(&root).unwrap(), ["a.txt"]);
}
