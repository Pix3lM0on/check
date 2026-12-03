#![cfg(unix)]

use serde_json::{Value, json};
use std::{
    fs,
    os::unix::fs::PermissionsExt,
    process::{Command, Output},
};

struct Fixture(tempfile::TempDir);

impl Fixture {
    fn new() -> Self {
        Self(tempfile::tempdir().unwrap())
    }

    fn install(&self, directory: &str, metadata: Value, script: Option<&str>, mode: u32) {
        let path = self.0.path().join("check/plugins").join(directory);
        fs::create_dir_all(&path).unwrap();
        fs::write(path.join("whoami.json"), metadata.to_string()).unwrap();
        if let Some(script) = script {
            let program = path.join("run");
            fs::write(&program, format!("#!/bin/sh\n{script}\n")).unwrap();
            fs::set_permissions(program, fs::Permissions::from_mode(mode)).unwrap();
        }
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_check"))
            .args(args)
            .current_dir(self.0.path())
            .env("XDG_DATA_HOME", self.0.path())
            .env("CHECK_PLUGIN_TIMEOUT_SECONDS", "1")
            .output()
            .unwrap()
    }
}

fn manifest(id: &str, paths: &[&[&str]]) -> Value {
    json!({
        "schema_version": 1, "protocol_version": 1, "id": id, "name": id,
        "version": "2.0.0", "executable": "run",
        "commands": paths.iter().map(|path| json!({
            "path": path, "description": "Fixture command", "arguments": "<args>",
            "argument_schema": {}
        })).collect::<Vec<_>>()
    })
}

fn report(output: Output, expected_exit: i32) -> Value {
    assert_eq!(output.status.code(), Some(expected_exit), "{output:?}");
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn help_discovers_all_commands_without_running_the_plugin() {
    let fixture = Fixture::new();
    fixture.install(
        "example",
        manifest("example", &[&["example"], &["example", "echo"]]),
        Some("touch executed"),
        0o755,
    );
    let help = report(fixture.run(&["--json", "help"]), 0);
    let commands = help["data"]["commands"].as_array().unwrap();
    assert!(
        commands
            .iter()
            .any(|entry| entry["usage"] == "example <args>")
    );
    assert!(
        commands
            .iter()
            .any(|entry| entry["usage"] == "example echo <args>")
    );
    assert_eq!(fixture.run(&["version"]).status.code(), Some(0));
    assert!(!fixture.0.path().join("executed").exists());
}

#[test]
fn executes_longest_match_and_forwards_arguments_without_shell_interpolation() {
    let fixture = Fixture::new();
    fixture.install(
        "example",
        manifest("example", &[&["example"], &["example", "echo"]]),
        Some(
            r#"
test "$CHECK_PLUGIN_PROTOCOL" = 1 &&
test "$CHECK_PLUGIN_COMMAND" = 'example echo' &&
test "$#" = 3 &&
test "$1" = 'two words' &&
test "$2" = '$(touch injected)' &&
test "$3" = '--json' || exit 9
printf '%s\n' 'debug output' >&2
printf '%s\n' '{"data":{"count":3},"text":"3 arguments"}'
"#,
        ),
        0o755,
    );
    let args = [
        "example",
        "echo",
        "two words",
        "$(touch injected)",
        "--",
        "--json",
    ];
    let human = fixture.run(&args);
    assert!(human.status.success(), "{human:?}");
    assert_eq!(human.stdout, b"3 arguments\n");
    let mut json_args = vec!["--json"];
    json_args.extend(args);
    assert_eq!(
        report(fixture.run(&json_args), 0),
        json!({
            "command": "example echo", "data": {"count": 3}
        })
    );
    assert!(!fixture.0.path().join("injected").exists());
}

#[test]
fn rejects_builtin_collisions_duplicates_and_invalid_metadata() {
    let fixture = Fixture::new();
    let script = Some("touch executed");
    fixture.install(
        "conflicts",
        manifest(
            "conflicts",
            &[
                &["cpu"],
                &["ram", "usage"],
                &["cpu", "temp", "extra"],
                &["help"],
                &["cpu", "frequency"],
            ],
        ),
        script,
        0o755,
    );
    for id in ["first", "second"] {
        fixture.install(id, manifest(id, &[&["shared"]]), script, 0o755);
    }
    for (directory, command) in [("dup-a", "one"), ("dup-b", "two")] {
        fixture.install(
            directory,
            manifest("duplicate-id", &[&[command]]),
            script,
            0o755,
        );
    }
    let mut invalid = manifest("invalid", &[&["invalid"]]);
    invalid.as_object_mut().unwrap().remove("name");
    fixture.install("invalid", invalid, script, 0o755);

    let output = fixture.run(&["--json", "help"]);
    let diagnostics = String::from_utf8_lossy(&output.stderr);
    assert!(diagnostics.contains("conflict") && diagnostics.contains("name"));
    let help = report(output, 0);
    let commands = help["data"]["commands"].as_array().unwrap();
    assert!(
        commands
            .iter()
            .any(|entry| entry["usage"] == "cpu frequency <args>")
    );
    for rejected in [
        "cpu",
        "ram usage",
        "cpu temp extra",
        "help",
        "shared",
        "one",
        "two",
        "invalid",
    ] {
        assert!(
            !commands
                .iter()
                .any(|entry| entry["usage"] == format!("{rejected} <args>"))
        );
    }
    assert_eq!(
        report(fixture.run(&["--json", "shared"]), 2)["error"]["kind"],
        "usage_error"
    );
    assert!(!fixture.0.path().join("executed").exists());
}

#[test]
fn reports_structured_plugin_failures_and_protocol_errors() {
    let fixture = Fixture::new();
    for (id, script, mode, exit, expected) in [
        (
            "usage",
            Some(
                r#"printf '%s' '{"error":{"kind":"usage_error","message":"bad argument"}}'; exit 2"#,
            ),
            0o755,
            2,
            "bad argument",
        ),
        (
            "failure",
            Some(r#"printf '%s' '{"error":{"kind":"check_error","message":"failed"}}'; exit 1"#),
            0o755,
            1,
            "failed",
        ),
        ("malformed", Some("printf '{'"), 0o755, 1, "response"),
        (
            "mismatch",
            Some(r#"printf '%s' '{"error":{"kind":"usage_error","message":"invalid"}}'; exit 1"#),
            0o755,
            1,
            "exit",
        ),
        ("crash", Some("kill -KILL $$"), 0o755, 1, "signal"),
        ("missing", None, 0o755, 1, "executable"),
        ("denied", Some("exit 0"), 0o644, 1, "Permission denied"),
        ("timeout", Some("sleep 30"), 0o755, 1, "timed out"),
        ("too-much", Some("yes"), 0o755, 1, "stdout"),
        ("diagnostics", Some("yes >&2"), 0o755, 1, "stderr"),
    ] {
        fixture.install(id, manifest(id, &[&[id]]), script, mode);
        let value = report(fixture.run(&["--json", id]), exit);
        assert!(
            value["error"]["message"]
                .as_str()
                .unwrap()
                .contains(expected),
            "{id}: {value}"
        );
        let kind = if exit == 2 {
            "usage_error"
        } else {
            "check_error"
        };
        assert_eq!(value["error"]["kind"], kind, "{id}");
    }
}

#[test]
fn rejects_an_executable_symlink_that_escapes_the_plugin() {
    use std::os::unix::fs::symlink;

    let fixture = Fixture::new();
    fixture.install("escape", manifest("escape", &[&["escape"]]), None, 0o755);
    let outside = fixture.0.path().join("outside");
    fs::write(&outside, "#!/bin/sh\ntouch executed\n").unwrap();
    fs::set_permissions(&outside, fs::Permissions::from_mode(0o755)).unwrap();
    symlink(outside, fixture.0.path().join("check/plugins/escape/run")).unwrap();

    let value = report(fixture.run(&["--json", "escape"]), 1);
    assert!(
        value["error"]["message"]
            .as_str()
            .unwrap()
            .contains("inside the plugin directory")
    );
    assert!(!fixture.0.path().join("executed").exists());
}

#[test]
fn timeout_covers_pipes_inherited_by_descendants() {
    let fixture = Fixture::new();
    fixture.install(
        "background",
        manifest("background", &[&["background"]]),
        Some(
            r#"
sleep 30 &
printf '%s\n' '{"data":{},"text":"premature success"}'
"#,
        ),
        0o755,
    );
    let value = report(fixture.run(&["--json", "background"]), 1);
    assert!(
        value["error"]["message"]
            .as_str()
            .unwrap()
            .contains("timed out")
    );
}

#[test]
fn rejects_output_with_ansi_control_characters() {
    let fixture = Fixture::new();
    fixture.install(
        "ansi",
        manifest("ansi", &[&["ansi"]]),
        Some(
            r#"
printf '%s\n' '{"data":{"nested":["\u001b[31mred"]},"text":"red"}'
"#,
        ),
        0o755,
    );
    let value = report(fixture.run(&["--json", "ansi"]), 1);
    assert!(
        value["error"]["message"]
            .as_str()
            .unwrap()
            .contains("invalid structured response")
    );
}
