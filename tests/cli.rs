use std::process::{Command, Output};

fn check(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_check"))
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn help_lists_registered_checks() {
    let output = check(&["help"]);
    assert!(output.status.success());
    let help = String::from_utf8(output.stdout).unwrap();
    for path in ["cpu temp", "cpu usage", "ram usage"] {
        assert!(help.contains(path));
    }
    assert_eq!(check(&["--help"]).stdout, help.as_bytes());
    assert_eq!(check(&[]).stdout, help.as_bytes());
}

#[test]
fn version_reports_the_package_version() {
    for flag in ["version", "--version"] {
        let output = check(&[flag]);
        assert!(output.status.success());
        assert_eq!(
            output.stdout,
            concat!("check ", env!("CARGO_PKG_VERSION"), "\n").as_bytes()
        );
    }
}

#[test]
fn invalid_commands_and_arguments_report_usage_errors() {
    for (args, message) in [
        (&["disk", "health"][..], "unknown command"),
        (&["cpu"][..], "incomplete command"),
        (&["cpu", "usage", "extra"][..], "check cpu usage"),
        (&["help", "extra"][..], "check help"),
    ] {
        let output = check(args);
        assert_eq!(output.status.code(), Some(2));
        assert!(output.stdout.is_empty());
        assert!(String::from_utf8_lossy(&output.stderr).contains(message));
    }
}

#[cfg(target_os = "linux")]
#[test]
fn live_ram_reports_percentage_and_mib() {
    let output = check(&["ram", "usage"]);
    assert!(output.status.success(), "{:?}", output.stderr);
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains('%'));
    assert!(text.contains("MiB"));
}

#[cfg(target_os = "linux")]
#[test]
fn live_cpu_reports_average_and_a_core() {
    let output = check(&["cpu", "usage"]);
    assert!(output.status.success(), "{:?}", output.stderr);
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.starts_with("Average: "));
    assert!(text.lines().skip(1).any(|line| line.starts_with("CPU ")));
}

fn json_output(output: Output, code: i32) -> serde_json::Value {
    assert_eq!(output.status.code(), Some(code));
    assert!(output.stderr.is_empty(), "{:?}", output.stderr);
    assert!(!output.stdout.contains(&0x1b));
    assert_eq!(output.stdout.split(|byte| *byte == b'\n').count(), 2);
    serde_json::from_slice(&output.stdout).unwrap()
}

#[cfg(target_os = "linux")]
#[test]
fn json_cpu_usage_has_numeric_or_null_percentages() {
    let report = json_output(check(&["cpu", "--json", "usage"]), 0);
    assert_eq!(report["command"], "cpu usage");
    let data = &report["data"];
    let valid_percent = |value: &serde_json::Value| {
        value.is_null() || value.as_f64().is_some_and(|p| (0.0..=100.0).contains(&p))
    };
    assert!(valid_percent(data.get("average_percent").unwrap()));
    let cores = data["cores"].as_array().unwrap();
    assert!(!cores.is_empty());
    assert!(
        cores.iter().all(|core| {
            core["cpu"].is_u64() && valid_percent(core.get("usage_percent").unwrap())
        })
    );
}

#[cfg(target_os = "linux")]
#[test]
fn json_ram_usage_has_numeric_mib_and_percent() {
    let report = json_output(check(&["ram", "usage", "--json"]), 0);
    assert_eq!(report["command"], "ram usage");
    let data = &report["data"];
    let used = data["used_mib"].as_f64().unwrap();
    let total = data["total_mib"].as_f64().unwrap();
    let percent = data["used_percent"].as_f64().unwrap();
    assert!(used >= 0.0 && total > 0.0 && used <= total);
    assert!((percent - 100.0 * used / total).abs() < 1e-10);
}

#[test]
fn json_cpu_temperature_reports_readings_or_check_error() {
    let output = check(&["--json", "cpu", "temp"]);
    if output.status.success() {
        let report = json_output(output, 0);
        assert_eq!(report["command"], "cpu temp");
        let sensors = report["data"]["sensors"].as_array().unwrap();
        assert!(!sensors.is_empty());
        assert!(sensors.iter().all(|sensor| sensor["celsius"].is_number()));
    } else {
        let report = json_output(output, 1);
        assert_eq!(report["error"]["kind"], "check_error");
        assert!(!report["error"]["message"].as_str().unwrap().is_empty());
    }
}

#[test]
fn json_help_version_and_usage_errors_follow_the_contract() {
    let help = json_output(check(&["--json", "help"]), 0);
    assert_eq!(help["command"], "help");
    assert_eq!(json_output(check(&["--json"]), 0), help);
    let version = json_output(check(&["version", "--json"]), 0);
    assert_eq!(version["data"]["version"], env!("CARGO_PKG_VERSION"));

    for args in [
        &["--json", "cpu", "something"][..],
        &["cpu", "temp", "extra", "--json"],
        &["--json", "ram", "usage", "--", "--json"],
    ] {
        let report = json_output(check(args), 2);
        assert_eq!(report["error"]["kind"], "usage_error");
        assert!(!report["error"]["message"].as_str().unwrap().is_empty());
    }
}
