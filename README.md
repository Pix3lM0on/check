# Check!
`check` is a command-line tool to... check. That's literally the name. To check stuff.

## Example usage
- `check cpu temp` - displays CPU temperature info
- `check cpu usage` - displays CPU usage including average and per core
- `check ram usage` - displays RAM usage percentage and usage in MiB

Run `check help` to list commands and `check version` to print the version.

## Installation

On Linux, build and install from the repository with Cargo:

```sh
cargo install --path . --locked
```

CPU usage uses two readings from `/proc/stat` about 200 ms apart and shows
one row per logical CPU. RAM usage uses `MemTotal - MemAvailable` from
`/proc/meminfo`. In containers, these files can reflect host-wide usage.
CPU temperature requires a readable CPU sensor exposed by a supported
driver in `/sys/class/hwmon`. Virtual machines may have no such sensor.

Check exits with 0 on success, 1 when a check cannot run, and 2 for invalid
commands or arguments.

## JSON output

Use `check --json cpu usage` or `check cpu usage --json`. The global
`--json` flag can appear anywhere before the `--` argument separator.
JSON mode writes one compact, newline-terminated object to stdout for
successes and errors, with no ANSI formatting. Without the flag, normal
output goes to stdout and errors go to stderr.

A successful command exits with 0 and returns its canonical command name
and structured data:

```json
{"command":"ram usage","data":{"used_percent":25.0,"used_mib":1024.0,"total_mib":4096.0}}
```

| Command | Fields in `data` |
| --- | --- |
| `cpu usage` | `average_percent` is a number or null. `cores` is an array of objects with integer `cpu` and numeric or null `usage_percent`, ordered by CPU ID. Null indicates an unavailable sample. |
| `cpu temp` | `sensors` is a nonempty array of objects with string `driver`, `device`, and `label`, and numeric `celsius`. Readings are ordered by driver, device, label, and temperature. |
| `ram usage` | `used_percent`, `used_mib`, and `total_mib` are numbers. |
| `help` | `usage` is a string. `commands` is an array of objects with string `usage` and `description`. Running Check without a command returns this same response. |
| `version` | `version` is a string. |

Percentages use a scale of 0 to 100. Field names identify units, and
numbers retain their precision independently of display rounding.

A failure returns an `error` object with a machine-readable `kind` and a
human-readable `message`. Use the exit code or `kind` in scripts.

```json
{"error":{"kind":"usage_error","message":"unknown command \"cpu something\""}}
```

| Exit code | Error kind | Meaning |
| --- | --- | --- |
| 1 | `check_error` | The check could not run, for example because there was no readable CPU temperature sensor. |
| 2 | `usage_error` | The command was unknown, incomplete, or received invalid arguments. |

Future checks and external plugins must provide typed data or structured
errors and use these same envelopes and exit codes. Check owns the
`--json` flag and rendering.

## Plugin development

Check resolves these paths without creating directories:

| Purpose | XDG variable | Default Check directory |
| --- | --- | --- |
| Configuration | `XDG_CONFIG_HOME` | `$HOME/.config/check` |
| Data | `XDG_DATA_HOME` | `$HOME/.local/share/check` |
| Cache | `XDG_CACHE_HOME` | `$HOME/.cache/check` |
| State | `XDG_STATE_HOME` | `$HOME/.local/state/check` |

An absolute override replaces the corresponding base path, then Check
appends `check`. Unset, empty, and relative values use the defaults.
If no absolute home directory can be resolved, only paths with valid
overrides are available.

External plugins live in one directory each under the Check data
directory's `plugins/` subdirectory. The discovery code scans immediate
child directories for regular `whoami.json` files up to 1 MiB. It collects
JSON objects and records unreadable or malformed manifests individually.
It skips symlinked child directories and flags symlinked manifests.

External commands appear in help and run only when invoked. Plugins execute
with your permissions and are not sandboxed. See the [plugin guide](docs/plugins.md)
for the manifest, process protocol, timeout settings, and example plugin.
