use std::io;
use std::os::unix::process::CommandExt;
use std::process::{Child, Command};

pub(super) struct PricingTree;

impl PricingTree {
    pub(super) fn prepare(command: &mut Command) -> Result<Self, String> {
        command.process_group(0);
        Ok(Self)
    }

    pub(super) fn attach(&self, _child: &Child) -> Result<(), String> {
        Ok(())
    }

    pub(super) fn stop(&self, child: &Child) -> Result<(), String> {
        const SIGKILL: i32 = 9;
        const ESRCH: i32 = 3;
        unsafe extern "C" {
            fn kill(pid: i32, signal: i32) -> i32;
        }
        let group = i32::try_from(child.id()).map_err(|error| error.to_string())?;
        // SAFETY: process_group(0) created a private group with the child's positive PID.
        if unsafe { kill(-group, SIGKILL) } == 0 {
            return Ok(());
        }
        let error = io::Error::last_os_error();
        if error.raw_os_error() == Some(ESRCH) {
            return Ok(());
        }
        Err(format!("cannot stop pricing group: {error}"))
    }
}
