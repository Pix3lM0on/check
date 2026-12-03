use crate::{
    checks, external,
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

const HELP_NAMES: &[&str] = &["help", "--help", "-h"];
const VERSION_NAMES: &[&str] = &["version", "--version", "-V"];

struct Registered<'a> {
    path: Vec<&'a str>,
    usage: &'a str,
    description: &'a str,
    handler: Handler<'a>,
}

enum Handler<'a> {
    BuiltIn(&'a Check),
    External(&'a external::Command),
}

impl<'a> From<&'a Check> for Registered<'a> {
    fn from(check: &'a Check) -> Self {
        Self {
            path: check.path.to_vec(),
            usage: check.usage,
            description: check.description,
            handler: Handler::BuiltIn(check),
        }
    }
}

impl<'a> From<&'a external::Command> for Registered<'a> {
    fn from(command: &'a external::Command) -> Self {
        Self {
            path: command.path.iter().map(String::as_str).collect(),
            usage: &command.usage,
            description: &command.description,
            handler: Handler::External(command),
        }
    }
}

pub fn run(args: &[OsString]) -> Result<Report, Error> {
    let first = args.first().and_then(|arg| arg.to_str());
    if first.is_some_and(|word| VERSION_NAMES.contains(&word)) {
        no_arguments(&args[1..], "version")?;
        return Ok(Report {
            command: "version".into(),
            data: Data::Version {
                version: env!("CARGO_PKG_VERSION"),
            },
        });
    }
    let wants_help = first.is_some_and(|word| HELP_NAMES.contains(&word));
    if wants_help {
        no_arguments(&args[1..], "help")?;
    }

    if !wants_help
        && let Some(check) = checks::BUILT_INS
            .iter()
            .filter(|check| {
                args.get(..check.path.len())
                    .is_some_and(|prefix| matches_path(prefix, check.path))
            })
            .max_by_key(|check| check.path.len())
    {
        // Reserved paths guarantee a plugin cannot win this match.
        return dispatch(&[Registered::from(check)], args);
    }

    let mut reserved: Vec<_> = checks::BUILT_INS.iter().map(|check| check.path).collect();
    reserved.extend(
        HELP_NAMES
            .iter()
            .chain(VERSION_NAMES)
            .map(std::slice::from_ref),
    );
    let plugins = external::load_commands(&reserved);
    let registry: Vec<_> = checks::BUILT_INS
        .iter()
        .map(Registered::from)
        .chain(plugins.iter().map(Registered::from))
        .collect();
    if wants_help || args.is_empty() {
        Ok(help(&registry))
    } else {
        dispatch(&registry, args)
    }
}

fn dispatch(registry: &[Registered<'_>], args: &[OsString]) -> Result<Report, Error> {
    // A longer registered path takes precedence over a command that accepts
    // the same tokens as arguments.
    let command = registry
        .iter()
        .filter(|command| {
            args.get(..command.path.len())
                .is_some_and(|prefix| matches_path(prefix, &command.path))
        })
        .max_by_key(|command| command.path.len());

    if let Some(command) = command {
        let remaining = &args[command.path.len()..];
        let data = match command.handler {
            Handler::BuiltIn(check) => (check.run)(remaining)?,
            Handler::External(plugin) => plugin.run(remaining)?,
        };
        return Ok(Report {
            command: command.path.join(" "),
            data,
        });
    }

    let rendered = args
        .iter()
        .map(|arg| arg.to_string_lossy())
        .collect::<Vec<_>>()
        .join(" ");
    let kind = if registry
        .iter()
        .any(|command| command.path.len() > args.len() && matches_path(args, &command.path))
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

fn help(registry: &[Registered<'_>]) -> Report {
    let mut commands = vec![
        HelpCommand {
            usage: HELP_NAMES.join(", "),
            description: "Show this help".into(),
        },
        HelpCommand {
            usage: VERSION_NAMES.join(", "),
            description: "Show the version".into(),
        },
    ];
    commands.extend(registry.iter().map(|command| HelpCommand {
        usage: command.usage.into(),
        description: command.description.into(),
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
        let checks = [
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
        let registry = checks.iter().map(Registered::from).collect::<Vec<_>>();
        let args = ["file", "count", "by", "m p3"].map(OsString::from);
        assert!(
            matches!(dispatch(&registry, &args), Ok(Report { command, data: Data::Version { version: "matched" } }) if command == "file count by")
        );
    }
}
