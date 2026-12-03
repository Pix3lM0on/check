use crate::{
    checks,
    output::{Data, Error, HelpCommand, Report},
};
use std::ffi::OsString;

pub fn take_global_flags(args: impl IntoIterator<Item = OsString>) -> (bool, Vec<OsString>) {
    let mut json = false;
    let mut options = true;
    let mut command_args = Vec::new();
    for arg in args {
        if options && arg == "--json" {
            json = true;
        } else if options && arg == "--" {
            options = false;
        } else {
            command_args.push(arg);
        }
    }
    (json, command_args)
}

pub struct Check {
    pub path: &'static [&'static str],
    pub usage: &'static str,
    pub description: &'static str,
    pub run: fn(&[OsString]) -> Result<Data, Error>,
}

pub fn no_arguments(args: &[OsString], usage: &str) -> Result<(), Error> {
    if args.is_empty() {
        Ok(())
    } else {
        Err(Error::Usage(format!("expected: check {usage}")))
    }
}

pub fn run(args: &[OsString]) -> Result<Report, Error> {
    let registry = checks::BUILT_INS;
    let Some((first, rest)) = args.split_first() else {
        return Ok(help(registry));
    };
    match first.to_str() {
        Some("help" | "--help" | "-h") => {
            no_arguments(rest, "help")?;
            Ok(help(registry))
        }
        Some("version" | "--version" | "-V") => {
            no_arguments(rest, "version")?;
            Ok(Report {
                command: "version".into(),
                data: Data::Version {
                    version: env!("CARGO_PKG_VERSION"),
                },
            })
        }
        _ => dispatch(registry, args),
    }
}

fn dispatch(registry: &[Check], args: &[OsString]) -> Result<Report, Error> {
    // A longer registered path takes precedence over a command that accepts
    // the same tokens as arguments.
    let command = registry
        .iter()
        .filter(|command| {
            args.get(..command.path.len())
                .is_some_and(|prefix| matches_path(prefix, command.path))
        })
        .max_by_key(|command| command.path.len());

    if let Some(command) = command {
        return Ok(Report {
            command: command.path.join(" "),
            data: (command.run)(&args[command.path.len()..])?,
        });
    }

    let rendered = args
        .iter()
        .map(|arg| arg.to_string_lossy())
        .collect::<Vec<_>>()
        .join(" ");
    let kind = if registry
        .iter()
        .any(|command| command.path.len() > args.len() && matches_path(args, command.path))
    {
        "incomplete command"
    } else {
        "unknown command"
    };
    Err(Error::Usage(format!("{kind} {rendered:?}")))
}

fn matches_path(args: &[OsString], path: &[&str]) -> bool {
    args.iter().zip(path).all(|(arg, word)| arg == word)
}

fn help(registry: &[Check]) -> Report {
    let mut commands = vec![
        HelpCommand {
            usage: "help, --help, -h",
            description: "Show this help",
        },
        HelpCommand {
            usage: "version, --version, -V",
            description: "Show the version",
        },
    ];
    commands.extend(registry.iter().map(|command| HelpCommand {
        usage: command.usage,
        description: command.description,
    }));
    Report {
        command: "help".into(),
        data: Data::Help {
            usage: "check [--json] <command>",
            commands,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn longest_path_wins_and_receives_only_its_arguments() {
        let registry = [
            Check {
                path: &["file"],
                usage: "file <path>",
                description: "",
                run: |_| panic!("the more specific check should run"),
            },
            Check {
                path: &["file", "count", "by"],
                usage: "file count by <extension>",
                description: "",
                run: |args| {
                    assert_eq!(args, [OsString::from("m p3")]);
                    Ok(Data::Version { version: "matched" })
                },
            },
        ];
        let args = ["file", "count", "by", "m p3"].map(OsString::from);
        assert!(
            matches!(dispatch(&registry, &args), Ok(Report { command, data: Data::Version { version: "matched" } }) if command == "file count by")
        );
    }
}
