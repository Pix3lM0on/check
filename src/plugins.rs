//! Read candidate manifests without registering or executing plugins.

use std::{
    fs::{self, File},
    io::{self, Read},
    path::{Path, PathBuf},
};

use serde_json::{Map, Value};

const METADATA_FILE: &str = "whoami.json";
const MAX_METADATA_BYTES: u64 = 1024 * 1024;

#[derive(Debug)]
pub struct Candidate {
    pub directory: PathBuf,
    pub metadata: Map<String, Value>,
}

#[derive(Debug)]
pub struct Issue {
    pub path: PathBuf,
    pub error: io::Error,
}

#[derive(Debug, Default)]
pub struct Discovery {
    pub candidates: Vec<Candidate>,
    pub issues: Vec<Issue>,
}

/// Scan immediate child directories for JSON objects. A candidate is not yet a
/// validated plugin. Missing roots and missing manifests are normal.
pub fn discover(root: &Path) -> io::Result<Discovery> {
    let entries = match fs::read_dir(root) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Discovery::default()),
        Err(error) => return Err(error),
    };

    let mut discovery = Discovery::default();
    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) => {
                discovery.issues.push(Issue {
                    path: root.to_owned(),
                    error,
                });
                continue;
            }
        };
        let directory = entry.path();
        match entry.file_type() {
            Ok(kind) if kind.is_dir() => {}
            Ok(_) => continue,
            Err(error) => {
                discovery.issues.push(Issue {
                    path: directory,
                    error,
                });
                continue;
            }
        }

        let path = directory.join(METADATA_FILE);
        match read_metadata(&path) {
            Ok(Some(metadata)) => discovery.candidates.push(Candidate {
                directory,
                metadata,
            }),
            Ok(None) => {}
            Err(error) => discovery.issues.push(Issue { path, error }),
        }
    }
    discovery
        .candidates
        .sort_by(|a, b| a.directory.cmp(&b.directory));
    discovery.issues.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(discovery)
}

fn read_metadata(path: &Path) -> io::Result<Option<Map<String, Value>>> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_file() => {}
        Ok(_) => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "expected a regular metadata file",
            ));
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    }

    let mut bytes = Vec::new();
    File::open(path)?
        .take(MAX_METADATA_BYTES + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_METADATA_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "plugin metadata exceeds 1 MiB",
        ));
    }
    serde_json::from_slice(&bytes)
        .map(Some)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
}
