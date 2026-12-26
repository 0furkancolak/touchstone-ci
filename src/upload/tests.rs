use super::*;
use crate::testing::Fixture;
use std::path::PathBuf;
use tar::{Archive, EntryType};

struct Packed {
    path: PathBuf,
    kind: EntryType,
    mode: u32,
    link: Option<PathBuf>,
    owner: (u64, u64),
    mtime: u64,
}

fn packed_files(source: &Path) -> Vec<Packed> {
    let mut bytes = Vec::new();
    pack(source, Path::new("workspace"), &mut bytes).unwrap();
    let mut archive = Archive::new(bytes.as_slice());
    let entries = archive.entries().unwrap().map(|entry| {
        let entry = entry.unwrap();
        let header = entry.header();
        Packed {
            path: entry.path().unwrap().into_owned(),
            kind: header.entry_type(),
            mode: header.mode().unwrap(),
            link: header.link_name().unwrap().map(|target| target.into_owned()),
            owner: (header.uid().unwrap(), header.gid().unwrap()),
            mtime: header.mtime().unwrap(),
        }
    });
    let mut files: Vec<_> = entries.collect();
    files.sort_by(|a, b| a.path.cmp(&b.path));
    files
}

/// What git knows replaces what Windows cannot keep.
#[cfg(windows)]
fn write_files(source: &Path) {
    fs::write(source.join("sub/plain"), "content").unwrap();
    fs::write(source.join("tool"), "").unwrap();
    fs::write(source.join("link"), "../outside").unwrap();
    let object = "0".repeat(40);
    let listing = format!("120000 {object} 0\tlink\0100644 {object} 0\tsub/plain\0100755 {object} 0\ttool\0");
    fs::write(source.with_file_name("source.modes"), listing).unwrap();
}

#[cfg(unix)]
fn write_files(source: &Path) {
    use std::os::unix::fs::{PermissionsExt, symlink};

    fs::write(source.join("sub/plain"), "content").unwrap();
    fs::set_permissions(source.join("sub/plain"), fs::Permissions::from_mode(0o600)).unwrap();
    fs::write(source.join("tool"), "").unwrap();
    fs::set_permissions(source.join("tool"), fs::Permissions::from_mode(0o700)).unwrap();
    symlink("../outside", source.join("link")).unwrap();
}

#[test]
fn files_belong_to_root_and_keep_their_type_mode_and_time() {
    let fixture = Fixture::with_steps(&["pass"]);
    let source = fixture.store.root().join("source");
    fs::create_dir_all(source.join("sub")).unwrap();
    write_files(&source);

    let files = packed_files(&source);
    let shown: Vec<_> =
        files.iter().map(|file| (file.path.to_str().unwrap(), file.kind, file.mode)).collect();
    let expected = [
        ("workspace", EntryType::Directory, 0o755),
        ("workspace/link", EntryType::Symlink, 0o755),
        ("workspace/sub", EntryType::Directory, 0o755),
        ("workspace/sub/plain", EntryType::Regular, 0o644),
        ("workspace/tool", EntryType::Regular, 0o755),
    ];
    assert_eq!(shown, expected);
    assert!(files.iter().all(|file| file.owner == (0, 0)));
    let link = files.iter().find(|file| file.kind == EntryType::Symlink).unwrap();
    assert_eq!(link.link.as_deref(), Some(Path::new("../outside")));
    let written = fs::metadata(source.join("sub/plain")).unwrap().modified().unwrap();
    assert_eq!(files[3].mtime, written.duration_since(UNIX_EPOCH).unwrap().as_secs());
}

#[test]
fn a_full_target_is_an_error() {
    let fixture = Fixture::with_steps(&["pass"]);
    fs::create_dir_all(fixture.store.root()).unwrap();
    #[cfg(windows)]
    fs::write(fixture.store.root().with_file_name("touchstone-ci.modes"), "").unwrap();
    let mut too_small = [0; 100];
    let error =
        pack(fixture.store.root(), Path::new("workspace"), &mut too_small.as_mut_slice()).unwrap_err();
    assert_eq!(error.downcast::<io::Error>().unwrap().kind(), io::ErrorKind::WriteZero);
}
