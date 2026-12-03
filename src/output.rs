use std::fmt::{self, Write as _};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

#[derive(Serialize)]
pub struct CoreUsage {
    pub cpu: u32,
    pub usage_percent: Option<f64>,
}

#[derive(Serialize)]
pub struct TemperatureSensor {
    pub driver: String,
    pub device: String,
    pub label: String,
    pub celsius: f64,
}

#[derive(Serialize)]
pub struct HelpCommand {
    pub usage: String,
    pub description: String,
}

#[derive(Serialize)]
#[serde(untagged)]
pub enum Data {
    CpuUsage {
        average_percent: Option<f64>,
        cores: Vec<CoreUsage>,
    },
    CpuTemp {
        sensors: Vec<TemperatureSensor>,
    },
    RamUsage {
        used_percent: f64,
        used_mib: f64,
        total_mib: f64,
    },
    Help {
        usage: &'static str,
        commands: Vec<HelpCommand>,
    },
    Plugin {
        #[serde(flatten)]
        data: Map<String, Value>,
        #[serde(skip)]
        text: String,
    },
    Version {
        version: &'static str,
    },
}

#[derive(Serialize)]
pub struct Report {
    pub command: String,
    pub data: Data,
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "kind", content = "message")]
pub enum Error {
    #[serde(rename = "usage_error")]
    Usage(String),
    #[serde(rename = "check_error")]
    Check(String),
}

impl Error {
    pub fn message(&self) -> &str {
        match self {
            Self::Usage(message) | Self::Check(message) => message,
        }
    }

    pub fn exit_code(&self) -> u8 {
        match self {
            Self::Usage(_) => 2,
            Self::Check(_) => 1,
        }
    }

    pub fn json(&self) -> serde_json::Result<String> {
        #[derive(Serialize)]
        struct Failure<'a> {
            error: &'a Error,
        }
        serde_json::to_string(&Failure { error: self })
    }
}

impl fmt::Display for Error {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Usage(message) => write!(
                out,
                "check: {message}\nRun 'check help' for available commands."
            ),
            Self::Check(message) => write!(out, "check: {message}"),
        }
    }
}

impl fmt::Display for Data {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::CpuUsage {
                average_percent,
                cores,
            } => {
                out.write_str("Average: ")?;
                write_percent(out, *average_percent)?;
                for core in cores {
                    write!(out, "\nCPU {}: ", core.cpu)?;
                    write_percent(out, core.usage_percent)?;
                }
                Ok(())
            }
            Self::CpuTemp { sensors } => {
                for (index, sensor) in sensors.iter().enumerate() {
                    if index > 0 {
                        out.write_char('\n')?;
                    }
                    write!(
                        out,
                        "{} ({}) {}: {:.1} °C",
                        sensor.driver, sensor.device, sensor.label, sensor.celsius
                    )?;
                }
                Ok(())
            }
            Self::RamUsage {
                used_percent,
                used_mib,
                total_mib,
            } => {
                write!(
                    out,
                    "RAM: {used_percent:.1}% used ({used_mib:.1} / {total_mib:.1} MiB)"
                )
            }
            Self::Help { usage, commands } => {
                write!(out, "Usage: {usage}\n\nCommands:")?;
                for command in commands {
                    write!(out, "\n  {:<23} {}", command.usage, command.description)?;
                }
                Ok(())
            }
            Self::Plugin { text, .. } => out.write_str(text),
            Self::Version { version } => write!(out, "check {version}"),
        }
    }
}

fn write_percent(out: &mut fmt::Formatter<'_>, percent: Option<f64>) -> fmt::Result {
    match percent {
        Some(percent) => write!(out, "{percent:.1}%"),
        None => out.write_str("unavailable"),
    }
}
