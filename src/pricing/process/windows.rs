use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle, RawHandle};
use std::os::windows::process::CommandExt;
use std::process::{Child, Command};
use std::ptr;

const CREATE_SUSPENDED: u32 = 4;
const TH32CS_SNAPTHREAD: u32 = 4;
const THREAD_SUSPEND_RESUME: u32 = 2;

#[repr(C)]
#[derive(Default)]
struct ThreadEntry {
    size: u32,
    usage: u32,
    thread: u32,
    process: u32,
    base_priority: i32,
    delta_priority: i32,
    flags: u32,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateJobObjectW(attributes: *const (), name: *const u16) -> RawHandle;
    fn AssignProcessToJobObject(job: RawHandle, process: RawHandle) -> i32;
    fn TerminateJobObject(job: RawHandle, exit_code: u32) -> i32;
    fn CreateToolhelp32Snapshot(flags: u32, process: u32) -> RawHandle;
    fn Thread32First(snapshot: RawHandle, entry: *mut ThreadEntry) -> i32;
    fn Thread32Next(snapshot: RawHandle, entry: *mut ThreadEntry) -> i32;
    fn OpenThread(access: u32, inherit: i32, thread: u32) -> RawHandle;
    fn ResumeThread(thread: RawHandle) -> u32;
}

pub(super) struct PricingTree(OwnedHandle);

impl PricingTree {
    pub(super) fn prepare(command: &mut Command) -> Result<Self, String> {
        // A launcher must not spawn descendants before the job owns it.
        command.creation_flags(CREATE_SUSPENDED);
        // SAFETY: null arguments request an unnamed job with default security.
        let job = unsafe { CreateJobObjectW(ptr::null(), ptr::null()) };
        owned(job)
            .map(Self)
            .map_err(|error| format!("cannot create pricing job: {error}"))
    }

    pub(super) fn attach(&self, child: &Child) -> Result<(), String> {
        // SAFETY: both handles stay live for the call.
        if unsafe { AssignProcessToJobObject(self.0.as_raw_handle(), child.as_raw_handle()) } == 0 {
            return Err(format!(
                "cannot assign pricing job: {}",
                io::Error::last_os_error()
            ));
        }
        resume(child.id()).map_err(|error| format!("cannot resume pricing command: {error}"))
    }

    pub(super) fn stop(&self, _child: &Child) -> Result<(), String> {
        // SAFETY: the job is private to this invocation and still owned here.
        if unsafe { TerminateJobObject(self.0.as_raw_handle(), 1) } == 0 {
            return Err(format!(
                "cannot stop pricing job: {}",
                io::Error::last_os_error()
            ));
        }
        Ok(())
    }
}

fn owned(handle: RawHandle) -> io::Result<OwnedHandle> {
    if handle.is_null() || handle.addr() == usize::MAX {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: each caller transfers a newly opened, valid kernel handle.
    Ok(unsafe { OwnedHandle::from_raw_handle(handle) })
}

fn resume(process: u32) -> io::Result<()> {
    // std::process closes the primary thread handle. Find it while the process
    // is still suspended, before it can create further threads.
    // SAFETY: the snapshot is owned until enumeration completes, and the
    // entry is a writable THREADENTRY32 with its size initialized.
    unsafe {
        let snapshot = owned(CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0))?;
        let mut entry = ThreadEntry {
            size: size_of::<ThreadEntry>() as u32,
            ..ThreadEntry::default()
        };
        let mut found = Thread32First(snapshot.as_raw_handle(), &mut entry);
        while found != 0 {
            if entry.process == process {
                let thread = owned(OpenThread(THREAD_SUSPEND_RESUME, 0, entry.thread))?;
                if ResumeThread(thread.as_raw_handle()) == u32::MAX {
                    return Err(io::Error::last_os_error());
                }
                return Ok(());
            }
            found = Thread32Next(snapshot.as_raw_handle(), &mut entry);
        }
        Err(io::Error::last_os_error())
    }
}
