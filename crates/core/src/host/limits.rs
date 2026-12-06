//! Memory cap and lifetime of one worker (ADR-009).
//!
//! Linux: the worker lowers its own `RLIMIT_DATA` at start (`apply_self`), which counts heap
//! and private writable mappings and so tracks real use; `RLIMIT_AS` would also count the
//! address space that threads and allocator arenas only reserve (measured in
//! `benchmarks/r1-core.md`). It cannot outlive the host: it exits when its stdin closes.
//! Windows: the host puts the child in a Job Object with a per-process memory limit and
//! kill-on-close, so closing the host's last handle (also when the host is killed) ends it.

use std::io;

/// Default cap per worker: 2 GiB (ADR-009).
pub const DEFAULT_MEMORY_LIMIT: u64 = 2 << 30;

/// Applies the cap and `no_new_privs` to the calling process. Called by the worker before it
/// reads any input. `no_new_privs` keeps a hostile file from gaining rights through a setuid
/// or file-capability binary the worker might be tricked into running; it cannot be undone.
#[cfg(target_os = "linux")]
pub fn apply_self(bytes: u64) -> io::Result<()> {
    use rustix::process::{Resource, Rlimit, setrlimit};
    setrlimit(
        Resource::Data,
        Rlimit {
            current: Some(bytes),
            maximum: Some(bytes),
        },
    )
    .map_err(io::Error::from)?;
    rustix::thread::set_no_new_privs(true).map_err(io::Error::from)
}

/// On Windows the host applies the cap through the Job Object; nothing to do in the worker.
#[cfg(not(target_os = "linux"))]
pub fn apply_self(_bytes: u64) -> io::Result<()> {
    Ok(())
}

#[cfg(windows)]
pub use job::Job;

#[cfg(windows)]
#[allow(unsafe_code)]
mod job {
    //! The only `unsafe` in the host: four Win32 calls on a handle this module owns.

    use std::io;
    use std::os::windows::io::AsRawHandle;
    use std::process::Child;

    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JOB_OBJECT_LIMIT_PROCESS_MEMORY, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JobObjectExtendedLimitInformation, SetInformationJobObject,
    };

    /// A Job Object that kills its processes when the last handle to it closes.
    pub struct Job(HANDLE);

    // SAFETY: a job handle is a kernel object reference with no thread affinity.
    unsafe impl Send for Job {}

    impl Job {
        /// Creates a job limited to `memory_limit` bytes per process, with kill-on-close.
        pub fn new(memory_limit: u64) -> io::Result<Self> {
            // SAFETY: null attributes and name are allowed; the result is checked below.
            let handle = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
            if handle.is_null() {
                return Err(io::Error::last_os_error());
            }
            let job = Self(handle);
            // SAFETY: an all-zero JOBOBJECT_EXTENDED_LIMIT_INFORMATION is a valid value.
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
            info.BasicLimitInformation.LimitFlags =
                JOB_OBJECT_LIMIT_PROCESS_MEMORY | JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            info.ProcessMemoryLimit = usize::try_from(memory_limit).unwrap_or(usize::MAX);
            // SAFETY: `info` is a live, correctly sized struct of the class named.
            let ok = unsafe {
                SetInformationJobObject(
                    job.0,
                    JobObjectExtendedLimitInformation,
                    std::ptr::from_ref(&info).cast(),
                    std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                )
            };
            if ok == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(job)
        }

        /// Puts `child` in the job. The child runs unlimited for the instants before this call.
        pub fn assign(&self, child: &Child) -> io::Result<()> {
            // SAFETY: both handles are valid for the duration of the call.
            let ok = unsafe { AssignProcessToJobObject(self.0, child.as_raw_handle() as HANDLE) };
            if ok == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        }
    }

    impl Drop for Job {
        fn drop(&mut self) {
            // SAFETY: the handle is owned by this value and closed once; kill-on-close ends
            // any process still in the job.
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
}
