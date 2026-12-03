mod checks;
mod cli;
mod external;
mod output;

use std::io::{self, Write};
use std::process::ExitCode;

fn main() -> ExitCode {
    let (json, args) = cli::take_global_flags(std::env::args_os().skip(1));
    let (result, code) = match cli::run(&args) {
        Ok(report) => {
            let text = if json {
                serde_json::to_string(&report)
            } else {
                Ok(report.data.to_string())
            };
            (text, 0)
        }
        Err(error) if json => (error.json(), error.exit_code()),
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::from(error.exit_code());
        }
    };
    let written = result.map_err(io::Error::other).and_then(|text| {
        let mut stdout = io::stdout().lock();
        writeln!(stdout, "{text}")?;
        stdout.flush()
    });
    match written {
        Ok(()) => ExitCode::from(code),
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => ExitCode::from(code),
        Err(error) => {
            eprintln!("check: {error}");
            ExitCode::FAILURE
        }
    }
}
