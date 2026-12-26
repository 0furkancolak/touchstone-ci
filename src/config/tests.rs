use super::*;

const STEP: &str = "[[steps]]\nname = 'test'\nrun = 'true'\n";

fn error_of(text: &str) -> String {
    format!("{:#}", Config::parse(text).unwrap_err())
}

fn error_with_limit(limit: &str) -> String {
    error_of(&format!("image = 'a'\n[limits]\n{limit}\n{STEP}"))
}

#[test]
fn defaults_are_restrictive() {
    let config = Config::parse(&format!("image = 'rust:1'\n{STEP}")).unwrap();
    assert_eq!(config.network, Network::None);
    assert_eq!(config.limits.memory_mb, 1024);
    assert_eq!(config.limits.step_timeout(), Duration::from_secs(600));
    assert_eq!(config.steps[0].run, "true");
}

#[test]
fn network_is_opened_only_by_name() {
    let config = Config::parse(&format!("image = 'a'\nnetwork = 'bridge'\n{STEP}")).unwrap();
    assert_eq!(config.network, Network::Bridge);
    assert!(error_of(&format!("image = 'a'\nnetwork = 'host'\n{STEP}")).contains("unknown variant"));
}

#[test]
fn rejects_unknown_fields() {
    assert!(error_of(&format!("image = 'a'\nnetwrok = 'none'\n{STEP}")).contains("unknown field"));
    assert!(error_with_limit("memory = 5").contains("unknown field"));
}

#[test]
fn rejects_images_that_docker_would_misread() {
    for image in ["", "--privileged", "a b", "a\\n"] {
        assert!(error_of(&format!("image = \"{image}\"\n{STEP}")).contains("`image`"), "{image}");
    }
}

#[test]
fn rejects_limits_out_of_range() {
    for limit in
        ["memory_mb = 1", "cpus = 0.0", "cpus = nan", "cpus = inf", "processes = 0", "step_seconds = 0"]
    {
        assert!(error_with_limit(limit).contains("must be between"), "{limit}");
    }
    assert!(error_with_limit("memory_mb = -1").contains("invalid value"));
}

#[test]
fn rejects_missing_or_empty_steps() {
    assert!(error_of("image = 'a'").contains("missing field `steps`"));
    assert!(error_of("image = 'a'\nsteps = []").contains("at least one step"));
    assert!(error_of("image = 'a'\n[[steps]]\nname = 'x'\nrun = ' '").contains("empty `run`"));
    assert!(error_of("image = 'a'\n[[steps]]\nname = ''\nrun = 'x'").contains("empty `name`"));
    assert!(error_of("image = 'a'\n[[steps]]\nname = \"\\u001b[2J\"\nrun = 'x'").contains("control"));
}

/// Windows has no endless file, so this one is only much too large.
#[cfg(windows)]
#[test]
fn does_not_read_large_files() {
    let path = std::env::temp_dir().join(format!("touchstone-ci-large-{}", std::process::id()));
    File::create(&path).unwrap().set_len(100 << 20).unwrap();
    let error = Config::load(&path).unwrap_err();
    std::fs::remove_file(path).unwrap();
    assert!(format!("{error:#}").contains("larger than"));
}

#[cfg(windows)]
#[test]
fn paths_are_written_as_in_the_container() {
    let error = error_of(&format!("image = 'a'\n{STEP}artifacts = ['out\\report']"));
    assert!(error.contains("with `/`"), "{error}");
}

#[cfg(unix)]
#[test]
fn does_not_read_endless_files() {
    let error = Config::load(Path::new("/dev/zero")).unwrap_err();
    assert!(format!("{error:#}").contains("larger than"));
}

#[test]
fn names_the_missing_file() {
    let error = Config::load(Path::new("/nonexistent/touchstone-ci.toml")).unwrap_err();
    assert!(error.to_string().contains("/nonexistent/touchstone-ci.toml"));
}

#[test]
fn one_or_several_images_can_be_given() {
    let images = |text: &str| Config::parse(&format!("{text}\n{STEP}")).unwrap().images;
    assert_eq!(images("image = 'a'"), ["a"]);
    assert_eq!(images("images = ['a', 'b']"), ["a", "b"]);
    for (text, reason) in [
        ("", "is needed"),
        ("images = []", "is needed"),
        ("image = 'a'\nimages = ['b']", "not both"),
        ("images = ['a', 'a']", "twice"),
        ("images = ['a', '--privileged']", "not an image name"),
    ] {
        assert!(error_of(&format!("{text}\n{STEP}")).contains(reason), "{text}");
    }
}

#[test]
fn rejects_paths_outside_the_repository() {
    for field in ["changed", "artifacts"] {
        for path in ["/etc", "../x", "a/../../x", "", ".", "a\\nb"] {
            let error = error_of(&format!("image = 'a'\n{STEP}{field} = [\"{path}\"]"));
            assert!(error.contains("not a relative path"), "{field} {path}: {error}");
        }
    }
}
