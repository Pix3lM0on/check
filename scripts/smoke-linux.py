"""Verify the shipped CLI in human and JSON modes."""

import json
import subprocess
import sys


def run(expected, *args):
    result = subprocess.run(
        [*sys.argv[1:], *args], capture_output=True, text=True, timeout=30
    )
    assert result.returncode in expected, (args, result)
    return result


def structured(expected, *args):
    result = run(expected, "--json", *args)
    assert not result.stderr and "\x1b" not in result.stdout, result
    assert len(result.stdout.splitlines()) == 1, result
    return result.returncode, json.loads(result.stdout)


version = sys.argv[1]
sys.argv.pop(1)
assert run({0}, "version").stdout == f"check {version}\n"
assert structured({0}, "version")[1] == {
    "command": "version",
    "data": {"version": version},
}
help_text = run({0}, "help").stdout
assert run({0}).stdout == help_text
help_report = structured({0}, "help")[1]
assert structured({0})[1] == help_report
assert help_report["command"] == "help"
for command in ("cpu usage", "cpu temp", "ram usage"):
    assert command in help_text
    assert any(entry["usage"] == command for entry in help_report["data"]["commands"])

assert run({0}, "cpu", "usage").stdout.startswith("Average: ")
cpu = structured({0}, "cpu", "usage")[1]
assert cpu["command"] == "cpu usage"
assert cpu["data"]["cores"]
for percent in [cpu["data"]["average_percent"]] + [
    core["usage_percent"] for core in cpu["data"]["cores"]
]:
    assert percent is None or 0 <= percent <= 100

assert "MiB" in run({0}, "ram", "usage").stdout
ram = structured({0}, "ram", "usage")[1]
assert ram["command"] == "ram usage"
assert 0 <= ram["data"]["used_mib"] <= ram["data"]["total_mib"]
assert 0 <= ram["data"]["used_percent"] <= 100

temperature = run({0, 1}, "cpu", "temp")
code, report = structured({temperature.returncode}, "cpu", "temp")
if code == 0:
    assert "°C" in temperature.stdout and report["data"]["sensors"]
    assert report["command"] == "cpu temp"
else:
    assert temperature.stderr and not temperature.stdout
    assert report["error"]["kind"] == "check_error"

assert run({2}, "cpu", "something").stderr.startswith("check: unknown command")
assert structured({2}, "cpu", "something")[1]["error"]["kind"] == "usage_error"
print("Verified all Check commands")
