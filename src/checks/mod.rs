mod cpu;
mod memory;
mod temperature;

use std::ffi::OsString;

use crate::{
    cli::{Check, no_arguments},
    output::{Data, Error},
};

pub const BUILT_INS: &[Check] = &[temperature::CHECK, cpu::CHECK, memory::CHECK];

fn run_linux(
    args: &[OsString],
    usage: &str,
    run: impl FnOnce() -> Result<Data, String>,
) -> Result<Data, Error> {
    no_arguments(args, usage)?;
    if cfg!(target_os = "linux") {
        run().map_err(Error::Check)
    } else {
        Err(Error::Check(format!("check {usage} requires Linux")))
    }
}
