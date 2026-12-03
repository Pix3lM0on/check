use std::{ffi::OsString, path::Path, process::ExitStatus};

#[cfg(unix)]
mod unix {
    use super::*;
    use std::{
        io::{self, Read},
        os::{fd::AsFd, unix::process::CommandExt},
        process::{Command, Stdio},
        thread,
        time::{Duration, Instant},
    };

    use rustix::{
        fs::{OFlags, fcntl_getfl, fcntl_setfl},
        process::{Pid, Signal, kill_process_group},
    };

    const STDOUT_LIMIT: usize = 1024 * 1024;
    const STDERR_LIMIT: usize = 64 * 1024;
    const TIMEOUT_VARIABLE: &str = "CHECK_PLUGIN_TIMEOUT_SECONDS";

    pub(super) fn run(
        executable: &Path,
        command: &str,
        args: &[OsString],
    ) -> Result<(ExitStatus, Vec<u8>), String> {
        let timeout = match std::env::var_os(TIMEOUT_VARIABLE) {
            None => Duration::from_secs(300),
            Some(value) => value
                .to_str()
                .and_then(|value| value.parse::<u64>().ok())
                .filter(|seconds| *seconds > 0)
                .map(Duration::from_secs)
                .ok_or_else(|| {
                    format!("{TIMEOUT_VARIABLE} must be a positive whole number of seconds")
                })?,
        };
        let mut child = Command::new(executable)
            .args(args)
            .env(
                "CHECK_PLUGIN_PROTOCOL",
                super::super::PROTOCOL_VERSION.to_string(),
            )
            .env("CHECK_PLUGIN_COMMAND", command)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .process_group(0)
            .spawn()
            .map_err(|error| format!("cannot launch executable: {error}"))?;
        let started = Instant::now();
        let mut stdout = child.stdout.take().expect("piped stdout");
        let mut stderr = child.stderr.take().expect("piped stderr");
        let mut output = Vec::new();
        let mut diagnostics = Vec::new();
        let status = (|| {
            set_nonblocking(&stdout)?;
            set_nonblocking(&stderr)?;
            loop {
                let stdout_closed = drain(&mut stdout, &mut output, STDOUT_LIMIT, "stdout")?;
                let stderr_closed = drain(&mut stderr, &mut diagnostics, STDERR_LIMIT, "stderr")?;
                // Keep the leader unreaped while a descendant still has a pipe open.
                if stdout_closed
                    && stderr_closed
                    && let Some(status) = child.try_wait().map_err(|error| error.to_string())?
                {
                    return Ok(status);
                }
                if started.elapsed() >= timeout {
                    return Err(format!("timed out after {} seconds", timeout.as_secs()));
                }
                thread::sleep(Duration::from_millis(5));
            }
        })();

        if status.is_err() {
            // The child has not been reaped, so its process-group ID is still reserved.
            if let Some(pid) = i32::try_from(child.id()).ok().and_then(Pid::from_raw) {
                let _ = kill_process_group(pid, Signal::KILL);
            }
            let _ = child.kill();
            let _ = child.wait();
        }
        Ok((status?, output))
    }

    fn set_nonblocking(pipe: impl AsFd) -> Result<(), String> {
        fcntl_getfl(&pipe)
            .and_then(|flags| fcntl_setfl(&pipe, flags | OFlags::NONBLOCK))
            .map_err(|error| format!("cannot configure output pipe: {error}"))
    }

    fn drain(
        pipe: &mut impl Read,
        buffer: &mut Vec<u8>,
        limit: usize,
        stream: &str,
    ) -> Result<bool, String> {
        let mut chunk = [0; 8192];
        loop {
            match pipe.read(&mut chunk) {
                Ok(0) => return Ok(true),
                Ok(count) if buffer.len() + count > limit => {
                    return Err(format!("{stream} exceeded {limit} bytes"));
                }
                Ok(count) => buffer.extend_from_slice(&chunk[..count]),
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => return Ok(false),
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) => return Err(format!("cannot read {stream}: {error}")),
            }
        }
    }
}

pub(super) fn run(
    executable: &Path,
    command: &str,
    args: &[OsString],
) -> Result<(ExitStatus, Vec<u8>), String> {
    #[cfg(unix)]
    return unix::run(executable, command, args);

    #[cfg(not(unix))]
    {
        let _ = (executable, command, args);
        Err("external plugin execution requires a Unix platform".into())
    }
}
