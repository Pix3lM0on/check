# External plugins

Plugins execute with the user's permissions and are not sandboxed. Install
and invoke only plugins you trust.

## `whoami.json` version 1

```json
{
  "schema_version": 1,
  "protocol_version": 1,
  "id": "example-file-tools",
  "name": "Example File Tools",
  "version": "0.1.0",
  "license": "MIT",
  "executable": "bin/file-tools",
  "commands": [
    {
      "path": ["files", "count"],
      "description": "Count files in a directory",
      "arguments": "<directory>"
    }
  ]
}
```

- Require integer `schema_version` and `protocol_version`. An unsupported version makes the plugin unavailable with a discovery diagnostic.
- Require nonempty `name` and `version` strings. The plugin version is independent of the manifest schema and process protocol versions. Optional `author`, `description`, `license`, and `homepage` fields accept nonempty strings. These fields use single-line plain text.
- Require a stable `id` and at least one command. IDs and command tokens use lowercase ASCII letters, digits, and internal hyphens, beginning with a letter. IDs are independent of directory names. Duplicate IDs make every candidate with that ID unavailable.
- Require an `executable` relative to the plugin directory. Reject absolute paths, parent traversal, and resolved paths outside the plugin directory. Check launches the resolved file directly. Native binaries and executable scripts with a shebang both work.
- Each command has a nonempty `path` and a one-line plain-text `description`. Optional `arguments` is a plain-text synopsis for help. Check validates the path and leaves argument validation to the plugin. Optional `argument_schema` is a reserved JSON object for future structured arguments and shell completion. Check currently ignores its contents.
- Reserve help and version spellings. Reject any external path equal to, an ancestor of, or a descendant of a built-in path. An external sibling such as `cpu frequency` can still be registered. Disable all claimants to an exact duplicate external command path and report the conflict. Distinct external paths use Check's existing longest-match rule.
- Keep discovery read-only. Report invalid manifests or conflicts alongside usable candidates. Check writes discovery diagnostics to stderr in either output mode.

## process protocol version 1

Check starts the plugin only after its registered command path matches an
explicit invocation. It does not launch plugins to build help, return the
version, or validate metadata. The child receives the remaining command
arguments as native process arguments, in their original order. Check
consumes the global `--json` flag and argument separator as it does for built-ins.

Check sets `CHECK_PLUGIN_PROTOCOL=1` and `CHECK_PLUGIN_COMMAND` to the canonical
command path joined by spaces. The child inherits the caller's working
directory and receives closed stdin in version 1. Its stdout contains
one UTF-8 JSON object, optionally followed by whitespace, in both output
modes. Use the structured error message for any diagnostic the user should
see. Check captures stderr separately and discards its contents.

A successful process exits with 0 and returns structured `data` plus a
plain-text `text` representation of the same result:

```json
{"data":{"count":12},"text":"12 files"}
```

Check wraps `data` in its existing `{"command": "...", "data": {...}}`
envelope for JSON mode and renders `text` in human mode. JSON measurements
use numeric values and field names that identify units. Plugin text and data
must omit ANSI formatting and control characters other than newline or tab.
Error messages must be nonempty, single-line plain text.

A failed process returns the existing error envelope and the matching exit
code:

```json
{"error":{"kind":"usage_error","message":"expected a directory argument"}}
```

| Child exit | Required response | Check exit |
| --- | --- | --- |
| 0 | Success with a JSON object in `data` and a string in `text` | 0 |
| 1 | Error with kind `check_error` and a string message | 1 |
| 2 | Error with kind `usage_error` and a string message | 2 |

Check converts a launch failure, signal termination, invalid response, or
unexpected or mismatched exit code into its own `check_error`. Check owns
final rendering and keeps the existing output streams and exit codes.
Execution currently uses Unix process groups and pipes. Check limits stdout
to 1 MiB and stderr to 64 KiB. Excess output produces a `check_error`.
The timeout defaults to 300 seconds. Set `CHECK_PLUGIN_TIMEOUT_SECONDS` to a
positive whole number of seconds to change it for an invocation. A timeout
ends the plugin process group. Check applies these limits in both output modes.

## Try the example

From the repository root, with Python 3 available:

```sh
cargo build --locked
plugin_data=$(mktemp -d)
mkdir -p "$plugin_data/check/plugins"
cp -R examples/plugins/example-file-tools "$plugin_data/check/plugins/"
XDG_DATA_HOME="$plugin_data" target/debug/check --json files count .
```
