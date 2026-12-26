use super::*;
use crate::testing::Fixture;
use std::io::Read;
use tar::{Builder, EntryType, Header};

fn entry(archive: &mut Builder<Vec<u8>>, kind: EntryType, name: &str, content: &str) {
    let mut header = Header::new_gnu();
    // Written directly, because the library refuses to build unsafe names.
    header.as_mut_bytes()[..name.len()].copy_from_slice(name.as_bytes());
    header.set_entry_type(kind);
    header.set_size(content.len() as u64);
    header.set_mode(0o777);
    if kind == EntryType::Symlink {
        header.set_link_name("/etc/passwd").unwrap();
    }
    header.set_cksum();
    archive.append(&header, content.as_bytes()).unwrap();
}

/// Unpacks into a directory of the fixture and returns it.
fn unpack_entries(fixture: &Fixture, entries: &[(EntryType, &str, &str)]) -> (PathBuf, Result<()>) {
    let mut archive = Builder::new(Vec::new());
    for (kind, name, content) in entries {
        entry(&mut archive, *kind, name, content);
    }
    let file = fixture.store.root().join("archive");
    fs::write(&file, archive.into_inner().unwrap()).unwrap();
    let target = fixture.store.root().join("unpacked/here");
    let result = unpack(&file, &target);
    (target, result)
}

#[test]
fn files_keep_their_place() {
    let fixture = Fixture::with_steps(&["pass"]);
    let entries = [(EntryType::Directory, "out/", ""), (EntryType::Regular, "out/sub/a.txt", "content")];
    let (target, result) = unpack_entries(&fixture, &entries);
    result.unwrap();
    assert_eq!(fs::read_to_string(target.join("out/sub/a.txt")).unwrap(), "content");
}

#[test]
fn paths_cannot_leave_the_target() {
    for name in ["../escaped", "/tmp/touchstone-ci-escaped", "a/../../escaped"] {
        let fixture = Fixture::with_steps(&["pass"]);
        let (target, result) = unpack_entries(&fixture, &[(EntryType::Regular, name, "x")]);
        assert!(result.is_err(), "{name}");
        assert!(!target.parent().unwrap().join("escaped").exists());
    }
}

/// On Linux these are ordinary names, so a step can create them.
#[cfg(windows)]
#[test]
fn names_with_another_meaning_on_windows_are_refused() {
    for name in
        ["..\\escaped", "C:\\escaped", "C:escaped", "file:hidden", "aux", "out/NUL.txt", "com1", "a.", "a "]
    {
        let fixture = Fixture::with_steps(&["pass"]);
        let (target, result) = unpack_entries(&fixture, &[(EntryType::Regular, name, "x")]);
        assert!(result.unwrap_err().to_string().contains("unsafe path"), "{name}");
        assert!(!target.exists(), "{name}");
    }
    for name in ["console.txt", "com10", "a.b.c", ".hidden"] {
        assert!(is_plain_relative(Path::new(name)), "{name}");
    }
}

#[test]
fn links_are_left_out() {
    let fixture = Fixture::with_steps(&["pass"]);
    let entries = [(EntryType::Symlink, "link", ""), (EntryType::Regular, "file", "x")];
    let (target, result) = unpack_entries(&fixture, &entries);
    result.unwrap();
    assert!(target.join("file").exists());
    assert!(fs::symlink_metadata(target.join("link")).is_err());
}

#[test]
fn size_is_limited_while_the_archive_arrives() {
    let fixture = Fixture::with_steps(&["pass"]);
    let path = fixture.store.root().join("bounded");
    let mut file = BoundedFile { file: File::create(&path).unwrap(), remaining: 10 };
    file.write_all(b"12345678").unwrap();
    assert!(file.write_all(b"12345678").unwrap_err().to_string().contains("artifacts_mb"));
    let mut written = String::new();
    File::open(path).unwrap().read_to_string(&mut written).unwrap();
    assert_eq!(written, "12345678");
}
