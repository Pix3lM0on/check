use std::fs;

use super::run_linux;
use crate::{cli::Check, output::Data};

pub const CHECK: Check = Check {
    path: &["ram", "usage"],
    usage: "ram usage",
    description: "Show used and total RAM in MiB and percent used",
    run: |args| run_linux(args, "ram usage", usage),
};

fn usage() -> Result<Data, String> {
    let path = "/proc/meminfo";
    let input = fs::read_to_string(path).map_err(|error| format!("{path}: {error}"))?;
    let (used, total) = usage_kib(&input)?;
    Ok(Data::RamUsage {
        used_percent: 100.0 * used as f64 / total as f64,
        used_mib: used as f64 / 1024.0,
        total_mib: total as f64 / 1024.0,
    })
}

fn usage_kib(input: &str) -> Result<(u64, u64), String> {
    let field = |key| {
        input
            .lines()
            .find_map(|line| {
                let (name, value) = line.split_once(':')?;
                (name == key).then_some(value)
            })
            .and_then(|value| {
                let mut fields = value.split_whitespace();
                let number = fields.next()?.parse().ok()?;
                (fields.next() == Some("kB")).then_some(number)
            })
            .ok_or_else(|| format!("/proc/meminfo: missing or invalid {key}"))
    };
    let total: u64 = field("MemTotal")?;
    let available = field("MemAvailable")?;
    let used = total
        .checked_sub(available)
        .filter(|_| total > 0)
        .ok_or("/proc/meminfo: invalid total or available RAM")?;
    Ok((used, total))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uses_available_memory_instead_of_free_memory() {
        let fixture = "MemTotal: 8192 kB\nMemFree: 1024 kB\nMemAvailable: 6144 kB\n";
        assert_eq!(usage_kib(fixture), Ok((2048, 8192)));
    }

    #[test]
    fn rejects_missing_or_inconsistent_fields() {
        assert!(usage_kib("MemTotal: 1024 kB\n").is_err());
        assert!(usage_kib("MemTotal: 0 kB\nMemAvailable: 0 kB").is_err());
        assert!(usage_kib("MemTotal: 1024 kB\nMemAvailable: 2048 kB").is_err());
    }
}
