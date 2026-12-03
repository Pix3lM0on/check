use std::fs;

use check::plugins::discover;

#[test]
fn missing_plugin_root_is_empty_and_is_not_created() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("check/plugins");
    let discovery = discover(&root).unwrap();
    assert!(discovery.candidates.is_empty());
    assert!(discovery.issues.is_empty());
    assert!(!root.exists());
}

#[test]
fn discovery_is_shallow_sorted_and_skips_bad_metadata() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    for (name, metadata) in [
        ("z-valid", r#"{"example": true}"#),
        ("a-valid", "{}"),
        ("b-malformed", "{"),
        ("c-array", "[]"),
    ] {
        let directory = root.join(name);
        fs::create_dir(&directory).unwrap();
        fs::write(directory.join("whoami.json"), metadata).unwrap();
    }
    fs::create_dir_all(root.join("container/nested")).unwrap();
    fs::write(root.join("container/nested/whoami.json"), "{}").unwrap();
    fs::write(root.join("unrelated"), "{}").unwrap();

    let discovery = discover(root).unwrap();
    assert_eq!(
        discovery
            .candidates
            .iter()
            .map(|candidate| candidate.directory.clone())
            .collect::<Vec<_>>(),
        [root.join("a-valid"), root.join("z-valid")]
    );
    assert_eq!(discovery.candidates[1].metadata["example"], true);
    assert_eq!(
        discovery
            .issues
            .iter()
            .map(|issue| issue.path.clone())
            .collect::<Vec<_>>(),
        [
            root.join("b-malformed/whoami.json"),
            root.join("c-array/whoami.json")
        ]
    );
}

#[cfg(unix)]
#[test]
fn discovery_does_not_follow_symlink_entries_or_metadata() {
    use std::os::unix::fs::symlink;

    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("plugins");
    let outside = temp.path().join("outside");
    fs::create_dir_all(root.join("linked-metadata")).unwrap();
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("whoami.json"), "{}").unwrap();
    symlink(&outside, root.join("linked-directory")).unwrap();
    symlink(
        outside.join("whoami.json"),
        root.join("linked-metadata/whoami.json"),
    )
    .unwrap();

    let discovery = discover(&root).unwrap();
    assert!(discovery.candidates.is_empty());
    assert_eq!(discovery.issues.len(), 1);
    assert_eq!(
        discovery.issues[0].path,
        root.join("linked-metadata/whoami.json")
    );
}

#[test]
fn rejects_a_plugin_root_that_is_a_file() {
    let temp = tempfile::NamedTempFile::new().unwrap();
    assert!(discover(temp.path()).is_err());
}

#[test]
fn oversized_metadata_is_reported_without_hiding_other_candidates() {
    let root = tempfile::tempdir().unwrap();
    let large = root.path().join("large");
    let small = root.path().join("small");
    fs::create_dir(&large).unwrap();
    fs::create_dir(&small).unwrap();
    fs::write(large.join("whoami.json"), " ".repeat(1024 * 1024) + "{}").unwrap();
    fs::write(small.join("whoami.json"), "{}").unwrap();

    let discovery = discover(root.path()).unwrap();
    assert_eq!(discovery.candidates.len(), 1);
    assert_eq!(discovery.candidates[0].directory, small);
    assert_eq!(discovery.issues.len(), 1);
    assert_eq!(discovery.issues[0].path, large.join("whoami.json"));
}
