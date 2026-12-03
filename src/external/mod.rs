mod process;

use std::{
    collections::BTreeMap,
    ffi::OsString,
    path::{Component, Path, PathBuf},
};

use check::{directories::Directories, plugins};
use serde::Deserialize;
use serde_json::{Map, Value};

use crate::output::{Data, Error};

const SCHEMA_VERSION: u32 = 1;
const PROTOCOL_VERSION: u32 = 1;

#[derive(Deserialize)]
struct Manifest {
    schema_version: u32,
    protocol_version: u32,
    id: String,
    name: String,
    version: String,
    author: Option<String>,
    description: Option<String>,
    license: Option<String>,
    homepage: Option<String>,
    executable: PathBuf,
    commands: Vec<Declaration>,
}

#[derive(Deserialize)]
struct Declaration {
    path: Vec<String>,
    description: String,
    arguments: Option<String>,
    // Reserved for a future argument vocabulary and shell completion.
    #[serde(rename = "argument_schema")]
    _argument_schema: Option<Map<String, Value>>,
}

pub struct Command {
    pub path: Vec<String>,
    pub usage: String,
    pub description: String,
    executable: PathBuf,
    directory: PathBuf,
}

impl Command {
    pub fn run(&self, args: &[OsString]) -> Result<Data, Error> {
        let launch_error =
            |error| Error::Check(format!("plugin {:?}: {error}", self.path.join(" ")));
        let executable = self.executable_path().map_err(launch_error)?;
        let (status, bytes) =
            process::run(&executable, &self.path.join(" "), args).map_err(launch_error)?;
        decode(status, &bytes).map_err(|error| match error {
            ProtocolError::Response(error) => error,
            ProtocolError::Invalid(message) => launch_error(message),
        })
    }

    fn executable_path(&self) -> Result<PathBuf, String> {
        let root = self
            .directory
            .canonicalize()
            .map_err(|error| format!("cannot resolve plugin directory: {error}"))?;
        let path = root
            .join(&self.executable)
            .canonicalize()
            .map_err(|error| format!("cannot resolve executable: {error}"))?;
        if !path.starts_with(&root) || !path.is_file() {
            return Err("executable must be a regular file inside the plugin directory".into());
        }
        Ok(path)
    }
}

pub fn load_commands(reserved: &[&[&str]]) -> Vec<Command> {
    let Some(root) = Directories::from_env().plugins() else {
        return Vec::new();
    };
    let discovery = match plugins::discover(&root) {
        Ok(discovery) => discovery,
        Err(error) => {
            diagnostic(&root, &error.to_string());
            return Vec::new();
        }
    };
    for issue in discovery.issues {
        diagnostic(&issue.path, &issue.error.to_string());
    }

    let mut manifests: BTreeMap<String, Vec<_>> = BTreeMap::new();
    for candidate in discovery.candidates {
        let manifest = serde_json::from_value::<Manifest>(Value::Object(candidate.metadata))
            .map_err(|error| format!("invalid whoami.json: {error}"))
            .and_then(validate);
        match manifest {
            Ok(manifest) => manifests
                .entry(manifest.id.clone())
                .or_default()
                .push((candidate.directory, manifest)),
            Err(error) => diagnostic(&candidate.directory, &error),
        }
    }

    let mut commands: BTreeMap<Vec<String>, Vec<Command>> = BTreeMap::new();
    for (id, entries) in manifests {
        if entries.len() > 1 {
            for (directory, _) in entries {
                diagnostic(&directory, &format!("conflicting plugin id {id:?}"));
            }
            continue;
        }
        for (directory, manifest) in entries {
            for declaration in manifest.commands {
                if reserved.iter().any(|path| {
                    declaration
                        .path
                        .iter()
                        .zip(*path)
                        .all(|(word, reserved_word)| word == reserved_word)
                }) {
                    diagnostic(
                        &directory,
                        &format!(
                            "command {:?} conflicts with a built-in command",
                            declaration.path.join(" ")
                        ),
                    );
                    continue;
                }
                let name = declaration.path.join(" ");
                let usage = match declaration.arguments {
                    Some(arguments) => format!("{name} {arguments}"),
                    None => name,
                };
                commands
                    .entry(declaration.path.clone())
                    .or_default()
                    .push(Command {
                        path: declaration.path,
                        usage,
                        description: declaration.description,
                        directory: directory.clone(),
                        executable: manifest.executable.clone(),
                    });
            }
        }
    }

    commands
        .into_values()
        .filter_map(|mut claims| {
            if claims.len() == 1 {
                claims.pop()
            } else {
                for claim in claims {
                    diagnostic(
                        &claim.directory,
                        &format!("conflicting command {:?}", claim.path.join(" ")),
                    );
                }
                None
            }
        })
        .collect()
}

fn diagnostic(path: &Path, message: &str) {
    eprintln!("check: plugin {path:?}: {message}");
}

fn validate(manifest: Manifest) -> Result<Manifest, String> {
    if manifest.schema_version != SCHEMA_VERSION || manifest.protocol_version != PROTOCOL_VERSION {
        return Err("unsupported schema or protocol version".into());
    }
    if !valid_word(&manifest.id) {
        return Err("invalid plugin id".into());
    }
    if !one_line(&manifest.name) || !one_line(&manifest.version) {
        return Err("name and version must be nonempty plain-text strings".into());
    }
    if [
        &manifest.author,
        &manifest.description,
        &manifest.license,
        &manifest.homepage,
    ]
    .into_iter()
    .flatten()
    .any(|value| !one_line(value))
    {
        return Err("optional plugin metadata must be nonempty plain-text strings".into());
    }
    if manifest.executable.as_os_str().is_empty()
        || !manifest
            .executable
            .components()
            .all(|part| matches!(part, Component::Normal(_)))
    {
        return Err("executable must be a relative path with no traversal".into());
    }
    if manifest.commands.is_empty()
        || manifest.commands.iter().any(|command| {
            command.path.is_empty()
                || !command.path.iter().all(|word| valid_word(word))
                || !one_line(&command.description)
                || command
                    .arguments
                    .as_deref()
                    .is_some_and(|arguments| !one_line(arguments))
        })
    {
        return Err("invalid command path, description, or argument synopsis".into());
    }
    Ok(manifest)
}

fn valid_word(word: &str) -> bool {
    word.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
        && !word.ends_with('-')
        && word
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

fn one_line(text: &str) -> bool {
    !text.trim().is_empty() && !text.chars().any(char::is_control)
}

fn plain_text(text: &str) -> bool {
    text.chars()
        .all(|c| !c.is_control() || matches!(c, '\n' | '\t'))
}

fn plain_data(value: &Value) -> bool {
    match value {
        Value::String(text) => plain_text(text),
        Value::Array(values) => values.iter().all(plain_data),
        Value::Object(object) => object
            .iter()
            .all(|(key, value)| plain_text(key) && plain_data(value)),
        _ => true,
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Success {
    data: Map<String, Value>,
    text: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Failure {
    error: Error,
}

enum ProtocolError {
    Response(Error),
    Invalid(String),
}

fn decode(status: std::process::ExitStatus, bytes: &[u8]) -> Result<Data, ProtocolError> {
    use ProtocolError::Invalid;
    let invalid_response = || Invalid("invalid structured response".into());
    match status.code() {
        Some(0) => {
            let Success { data, text } =
                serde_json::from_slice(bytes).map_err(|_| invalid_response())?;
            if !plain_text(&text)
                || !data
                    .iter()
                    .all(|(key, value)| plain_text(key) && plain_data(value))
            {
                return Err(invalid_response());
            }
            Ok(Data::Plugin { data, text })
        }
        Some(code @ (1 | 2)) => {
            let Failure { error } =
                serde_json::from_slice(bytes).map_err(|_| invalid_response())?;
            if i32::from(error.exit_code()) != code {
                return Err(Invalid("response does not match the exit code".into()));
            }
            if !one_line(error.message()) {
                return Err(invalid_response());
            }
            Err(ProtocolError::Response(error))
        }
        Some(code) => Err(Invalid(format!("unexpected exit code {code}"))),
        None => Err(Invalid(format!("terminated by a signal ({status})"))),
    }
}
