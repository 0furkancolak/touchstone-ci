use super::*;

fn plain(path: &str) -> PathBuf {
    without_verbatim_prefix(path.into())
}

#[test]
fn other_programs_get_a_path_that_they_understand() {
    assert_eq!(plain(r"\\?\C:\a b\c").as_os_str(), r"C:\a b\c");
    assert_eq!(plain(r"\\?\C:\").as_os_str(), r"C:\");
    assert_eq!(plain(r"\\?\UNC\server\share\a").as_os_str(), r"\\server\share\a");
    assert_eq!(plain(r"C:\a").as_os_str(), r"C:\a");
}

#[test]
fn a_long_path_keeps_the_prefix_that_it_needs() {
    let long = format!(r"\\?\C:\{}", "a".repeat(300));
    assert_eq!(plain(&long), PathBuf::from(&long));
}
