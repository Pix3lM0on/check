use std::{fs, io, path::Path};

use super::run_linux;
use crate::{
    cli::Check,
    output::{Data, TemperatureSensor},
};

pub const CHECK: Check = Check {
    path: &["cpu", "temp"],
    usage: "cpu temp",
    description: "Show CPU temperatures from supported Linux sensors",
    run: |args| run_linux(args, "cpu temp", temperature),
};

fn temperature() -> Result<Data, String> {
    collect_temperature(Path::new("/sys/class/hwmon"))
}

fn collect_temperature(hwmon: &Path) -> Result<Data, String> {
    let mut readings = match read_hwmon(hwmon) {
        Ok(readings) => readings,
        Err(error) if error.kind() == io::ErrorKind::NotFound => Vec::new(),
        Err(error) => return Err(format!("{}: {error}", hwmon.display())),
    };
    if readings.is_empty() {
        return Err(format!(
            "no readable CPU temperature sensors found in {}",
            hwmon.display()
        ));
    }
    readings.sort_unstable_by(|a, b| {
        (&a.driver, &a.device, &a.label)
            .cmp(&(&b.driver, &b.device, &b.label))
            .then_with(|| a.celsius.total_cmp(&b.celsius))
    });
    Ok(Data::CpuTemp { sensors: readings })
}

fn read_hwmon(root: &Path) -> io::Result<Vec<TemperatureSensor>> {
    let mut readings = Vec::new();
    for device in fs::read_dir(root)?.flatten() {
        let path = device.path();
        let Ok(name) = fs::read_to_string(path.join("name")) else {
            continue;
        };
        let driver = name.trim();
        if !is_cpu_driver(driver) {
            continue;
        }
        let Ok(files) = fs::read_dir(&path) else {
            continue;
        };
        for file in files.flatten() {
            if let Some(reading) = read_sensor(&file.path(), driver) {
                readings.push(reading);
            }
        }
    }
    Ok(readings)
}

fn is_cpu_driver(driver: &str) -> bool {
    matches!(
        driver,
        "coretemp" | "k10temp" | "k8temp" | "zenpower" | "cpu_thermal"
    )
}

fn read_sensor(path: &Path, driver: &str) -> Option<TemperatureSensor> {
    let channel = path.file_name()?.to_str()?.strip_suffix("_input")?;
    let number = channel.strip_prefix("temp")?;
    if number.is_empty() || !number.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let raw = fs::read_to_string(path).ok()?;
    let celsius = raw.trim().parse::<i64>().ok()? as f64 / 1000.0;
    let label = fs::read_to_string(path.with_file_name(format!("{channel}_label"))).ok();
    let label = label
        .as_deref()
        .map(str::trim)
        .filter(|label| !label.is_empty());
    let device = path.parent()?.file_name()?.to_str()?;
    Some(TemperatureSensor {
        driver: driver.into(),
        device: device.into(),
        label: label.unwrap_or(channel).into(),
        celsius,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_cpu_sensors_and_ignores_unrelated_inputs() {
        let root = tempfile::tempdir().unwrap();
        let cpu = root.path().join("hwmon0");
        let gpu = root.path().join("hwmon1");
        fs::create_dir(&cpu).unwrap();
        fs::create_dir(&gpu).unwrap();
        for (dir, filename, contents) in [
            (&cpu, "name", "coretemp\n"),
            (&cpu, "temp1_input", "42500\n"),
            (&cpu, "temp1_label", "Package id 0\n"),
            (&cpu, "temp2_input", "invalid\n"),
            (&cpu, "in1_input", "1234\n"),
            (&gpu, "name", "amdgpu\n"),
            (&gpu, "temp1_input", "51000\n"),
        ] {
            fs::write(dir.join(filename), contents).unwrap();
        }
        let data = collect_temperature(root.path()).unwrap();
        assert_eq!(data.to_string(), "coretemp (hwmon0) Package id 0: 42.5 °C");
        let report = crate::output::Report {
            command: "cpu temp".into(),
            data,
        };
        assert_eq!(
            serde_json::to_value(report).unwrap(),
            serde_json::json!({
                "command": "cpu temp",
                "data": {"sensors": [{
                    "driver": "coretemp",
                    "device": "hwmon0",
                    "label": "Package id 0",
                    "celsius": 42.5
                }]}
            })
        );
    }
}
