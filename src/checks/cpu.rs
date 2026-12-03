use std::{collections::BTreeMap, fs, thread, time::Duration};

use super::run_linux;
use crate::{
    cli::Check,
    output::{CoreUsage, Data},
};

pub const CHECK: Check = Check {
    path: &["cpu", "usage"],
    usage: "cpu usage",
    description: "Show average and per-core CPU usage",
    run: |args| run_linux(args, "cpu usage", usage),
};

#[derive(Clone, Copy, Debug, Default)]
struct Counters([u64; 8]);

impl Counters {
    fn percent_since(self, previous: Self) -> Option<f64> {
        let mut total = 0.0;
        let mut busy = 0.0;
        for (index, (now, before)) in self.0.into_iter().zip(previous.0).enumerate() {
            let ticks = now.checked_sub(before)? as f64;
            total += ticks;
            // idle and iowait are the two non-busy counters in /proc/stat.
            if index != 3 && index != 4 {
                busy += ticks;
            }
        }
        (total > 0.0).then(|| 100.0 * busy / total)
    }
}

struct Sample {
    average: Counters,
    cores: BTreeMap<u32, Counters>,
}

fn usage() -> Result<Data, String> {
    let before = read_sample()?;
    thread::sleep(Duration::from_millis(200));
    let after = read_sample()?;
    let cores = after
        .cores
        .into_iter()
        .map(|(cpu, counters)| CoreUsage {
            cpu,
            usage_percent: before
                .cores
                .get(&cpu)
                .and_then(|old| counters.percent_since(*old)),
        })
        .collect();
    Ok(Data::CpuUsage {
        average_percent: after.average.percent_since(before.average),
        cores,
    })
}

fn read_sample() -> Result<Sample, String> {
    let input = fs::read_to_string("/proc/stat").map_err(|error| format!("/proc/stat: {error}"))?;
    parse_sample(&input)
}

fn parse_sample(input: &str) -> Result<Sample, String> {
    let mut average = None;
    let mut cores = BTreeMap::new();
    for line in input.lines() {
        let mut fields = line.split_whitespace();
        let Some(name) = fields.next() else { continue };
        let Some(suffix) = name.strip_prefix("cpu") else {
            continue;
        };
        let invalid = || format!("/proc/stat: invalid counters for {name}");
        let mut counters = Counters::default();
        for (index, value) in counters.0.iter_mut().enumerate() {
            match fields.next() {
                Some(field) => *value = field.parse().map_err(|_| invalid())?,
                None if index < 4 => return Err(invalid()),
                None => break,
            }
        }
        // guest and guest_nice are already included in user and nice.
        if suffix.is_empty() {
            average = Some(counters);
        } else {
            cores.insert(suffix.parse().map_err(|_| invalid())?, counters);
        }
    }
    Ok(Sample {
        average: average.ok_or("/proc/stat: missing aggregate CPU counters")?,
        cores,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calculates_busy_ticks_without_counting_guest_time_twice() {
        let before =
            parse_sample("cpu 10 0 0 10 0 0 0 0 2 0\ncpu10 0 0 0 0\ncpu2 0 0 0 0").unwrap();
        let after = parse_sample("cpu 20 0 0 15 5 0 0 0 12 0").unwrap();
        assert_eq!(after.average.percent_since(before.average), Some(50.0));
        assert_eq!(before.cores.keys().copied().collect::<Vec<_>>(), [2, 10]);
    }

    #[test]
    fn handles_stalled_reset_and_malformed_counters() {
        let empty = Counters::default();
        let after = Counters([1; 8]);
        assert_eq!(empty.percent_since(empty), None);
        assert_eq!(empty.percent_since(after), None);
        assert!(parse_sample("cpu 10 0 0").is_err());
        assert!(parse_sample("intr 42").is_err());
    }
}
