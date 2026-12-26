use super::*;

fn error_of(text: &str) -> String {
    format!("{:#}", LocalSettings::parse(text).unwrap_err())
}

fn cache(source: &str, target: &str) -> String {
    format!("[[cache]]\nsource = '{source}'\ntarget = '{target}'")
}

#[test]
fn everything_is_optional() {
    let settings = LocalSettings::parse("").unwrap();
    assert!(settings.notify.is_none() && settings.caches.is_empty());
    assert_eq!(LocalSettings::parse("[notify]\nrun = 'x'").unwrap().notify.unwrap().timeout_seconds, 10);
}

#[test]
fn rejects_bad_notify_settings() {
    assert!(error_of("[notify]\nrun = ' '").contains("empty"));
    assert!(error_of("[notify]\nrun = 'x'\ntimeout_seconds = 0").contains("must be between"));
    assert!(error_of("[notify]\nrun = 'x'\ncommand = 'y'").contains("unknown field"));
}

#[test]
fn cache_source_has_its_links_resolved() {
    let settings =
        LocalSettings::parse(&cache(concat!(env!("CARGO_MANIFEST_DIR"), "/src/.."), "/cache")).unwrap();
    assert_eq!(
        settings.caches[0].source,
        resolved_path::resolve(Path::new(env!("CARGO_MANIFEST_DIR"))).unwrap()
    );
}

/// macOS has no /run, but the disk with /Users and /private has a second path there.
#[cfg(target_os = "macos")]
const EXPOSING_SYSTEM_DIRS: [&str; 7] =
    ["/", "/var", "/private", "/var/run", "/System", "/System/Volumes/Data", "/System/Volumes/Data/private"];
#[cfg(all(unix, not(target_os = "macos")))]
const EXPOSING_SYSTEM_DIRS: [&str; 4] = ["/", "/var", "/run", "/var/run"];

#[cfg(windows)]
#[test]
fn rejects_sources_that_expose_the_host() {
    let variable = |name| std::env::var(name).unwrap();
    let home = variable("USERPROFILE");
    let sources = [
        r"C:\".to_owned(),
        home.to_uppercase(),
        format!(r"{home}\AppData"),
        format!(r"{home}\AppData\Local\Microsoft"),
        variable("ProgramData"),
        variable("SystemRoot"),
        format!(r"\\?\{home}"),
    ];
    for source in sources {
        let error = error_of(&cache(&source, "/cache"));
        assert!(error.contains("would expose"), "{source}: {error}");
    }
    let temp_dir = std::env::temp_dir();
    LocalSettings::parse(&cache(temp_dir.to_str().unwrap(), "/cache")).unwrap();
}

/// The share `C$` is the whole drive C.
#[cfg(windows)]
#[test]
fn rejects_sources_that_are_not_on_a_drive() {
    let error = checked_source(Path::new(r"\\localhost\C$\Windows\Temp")).unwrap_err();
    assert!(error.to_string().contains("not on a drive with a letter"), "{error:#}");
}

#[cfg(windows)]
#[test]
fn rejects_targets_that_are_paths_of_windows() {
    for target in [r"C:\cache", r"\cache", "C:/cache", r"/a\..\workspace"] {
        let error = error_of(&cache(env!("CARGO_MANIFEST_DIR"), target));
        assert!(error.contains("not an absolute path"), "{target}: {error}");
    }
}

#[cfg(windows)]
#[test]
fn rejects_a_notify_command_with_several_lines() {
    assert!(error_of("[notify]\nrun = '''echo 1\necho 2'''").contains("several lines"));
    LocalSettings::parse("[notify]\nrun = '''echo 1\n'''").unwrap();
}

#[cfg(unix)]
#[test]
fn rejects_sources_that_expose_the_host() {
    let home = std::env::var("HOME").unwrap();
    for source in EXPOSING_SYSTEM_DIRS.into_iter().chain([home.as_str()]) {
        assert!(error_of(&cache(source, "/cache")).contains("would expose"), "{source}");
    }
}

#[cfg(target_os = "macos")]
#[test]
fn rejects_macos_paths_to_private_files() {
    let home = std::fs::canonicalize(std::env::var("HOME").unwrap()).unwrap().display().to_string();
    for source in [format!("/System/Volumes/Data{home}"), format!("{home}/Library")] {
        assert!(error_of(&cache(&source, "/cache")).contains("would expose"), "{source}");
    }
}

#[test]
fn rejects_sources_that_are_not_directories() {
    assert!(error_of(&cache("relative", "/cache")).contains("absolute"));
    let missing = if cfg!(windows) { r"C:\nonexistent" } else { "/nonexistent" };
    assert!(error_of(&cache(missing, "/cache")).contains("no cache source"));
    assert!(error_of(&cache(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml"), "/c")).contains("directory"));
}

#[test]
fn rejects_targets_that_change_the_mount() {
    for target in ["/", "cache", "/workspace", "/workspace/target", "/a/../workspace", "/a,readonly=false"] {
        assert!(error_of(&cache(env!("CARGO_MANIFEST_DIR"), target)).contains("cache"), "{target}");
    }
}

#[test]
fn rejects_jobs_and_keep_out_of_range() {
    let settings = LocalSettings::parse("jobs = 4\nkeep = 20").unwrap();
    assert_eq!((settings.jobs, settings.keep), (Some(4), Some(20)));
    assert!(error_of("jobs = 0").contains("must be between"));
    assert!(error_of("keep = 0").contains("at least one"));
}
