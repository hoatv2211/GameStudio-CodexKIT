//! Process-tree containment shared by backend-owned subprocess callers.

use std::io;
use std::ops::{Deref, DerefMut};
use std::process::{Child, Command};

#[cfg(unix)]
use std::os::unix::process::CommandExt;
#[cfg(windows)]
use std::os::windows::io::AsRawHandle;
#[cfg(windows)]
use std::os::windows::process::CommandExt;
#[cfg(windows)]
use std::sync::Arc;
#[cfg(windows)]
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
#[cfg(windows)]
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Thread32First, Thread32Next, TH32CS_SNAPTHREAD, THREADENTRY32,
};
#[cfg(windows)]
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
    SetInformationJobObject, TerminateJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
};
#[cfg(windows)]
use windows_sys::Win32::System::Threading::{
    OpenThread, ResumeThread, CREATE_SUSPENDED, THREAD_SUSPEND_RESUME,
};

/// A child assigned to a containment boundary before it is exposed to callers.
pub struct ManagedChild {
    child: Child,
    tree: ProcessTree,
}

impl ManagedChild {
    /// Stop every process in the managed boundary. Call `wait` afterwards to reap it.
    pub fn terminate_tree(&mut self) {
        self.tree.terminate(self.child.id());
        let _ = self.child.kill();
    }

    /// Stop the process tree and reap the direct child before returning.
    pub fn terminate_and_reap(&mut self) {
        self.terminate_tree();
        let _ = self.child.wait();
    }
}

impl Drop for ManagedChild {
    fn drop(&mut self) {
        // An early monitoring error must never orphan a process tree.
        self.terminate_and_reap();
    }
}

impl Deref for ManagedChild {
    type Target = Child;

    fn deref(&self) -> &Self::Target {
        &self.child
    }
}

impl DerefMut for ManagedChild {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.child
    }
}

/// Spawn a command into a process-tree containment boundary without invoking a shell.
pub fn spawn_process_tree(command: &mut Command) -> io::Result<ManagedChild> {
    configure_process_tree(command);
    let mut child = command.spawn()?;
    let tree = match ProcessTree::assign(&child) {
        Ok(tree) => tree,
        Err(error) => {
            let _ = child.kill();
            let _ = child.wait();
            return Err(error);
        }
    };
    if let Err(error) = resume_contained_child(&child) {
        tree.terminate(child.id());
        let _ = child.kill();
        let _ = child.wait();
        return Err(error);
    }
    Ok(ManagedChild { child, tree })
}

#[cfg(unix)]
fn configure_process_tree(command: &mut Command) {
    // A dedicated process group lets cancellation kill descendants as well as the child.
    unsafe {
        command.pre_exec(|| {
            if libc::setpgid(0, 0) == -1 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        });
    }
}

#[cfg(all(not(unix), not(windows)))]
fn configure_process_tree(_: &mut Command) {}

#[cfg(windows)]
fn configure_process_tree(command: &mut Command) {
    // The primary thread cannot execute or create descendants before Job assignment.
    command.creation_flags(CREATE_SUSPENDED);
}

#[cfg(not(windows))]
fn resume_contained_child(_: &Child) -> io::Result<()> {
    Ok(())
}

#[cfg(windows)]
fn resume_contained_child(child: &Child) -> io::Result<()> {
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0);
        if snapshot == -1isize as HANDLE {
            return Err(io::Error::last_os_error());
        }
        let mut entry = std::mem::zeroed::<THREADENTRY32>();
        entry.dwSize = std::mem::size_of::<THREADENTRY32>() as u32;
        let mut found = Thread32First(snapshot, &mut entry) != 0;
        while found {
            if entry.th32OwnerProcessID == child.id() {
                let thread = OpenThread(THREAD_SUSPEND_RESUME, 0, entry.th32ThreadID);
                if thread.is_null() {
                    CloseHandle(snapshot);
                    return Err(io::Error::last_os_error());
                }
                let resumed = ResumeThread(thread);
                let error = if resumed == u32::MAX {
                    Err(io::Error::last_os_error())
                } else {
                    Ok(())
                };
                CloseHandle(thread);
                CloseHandle(snapshot);
                return error;
            }
            found = Thread32Next(snapshot, &mut entry) != 0;
        }
        CloseHandle(snapshot);
        Err(io::Error::new(
            io::ErrorKind::NotFound,
            "suspended process primary thread was not found",
        ))
    }
}

#[cfg(windows)]
#[derive(Clone)]
struct ProcessTree(Arc<ProcessTreeInner>);

#[cfg(windows)]
struct ProcessTreeInner {
    handle: HANDLE,
}

#[cfg(windows)]
unsafe impl Send for ProcessTreeInner {}
#[cfg(windows)]
unsafe impl Sync for ProcessTreeInner {}

#[cfg(windows)]
impl Drop for ProcessTreeInner {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.handle);
        }
    }
}

#[cfg(windows)]
impl ProcessTree {
    fn assign(child: &Child) -> io::Result<Self> {
        unsafe {
            let handle = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if handle.is_null() {
                return Err(io::Error::last_os_error());
            }
            let mut limits = std::mem::zeroed::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            if SetInformationJobObject(
                handle,
                JobObjectExtendedLimitInformation,
                &limits as *const _ as *const _,
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            ) == 0
            {
                let error = io::Error::last_os_error();
                TerminateJobObject(handle, 1);
                CloseHandle(handle);
                return Err(error);
            }
            if AssignProcessToJobObject(handle, child.as_raw_handle() as HANDLE) == 0 {
                let error = io::Error::last_os_error();
                CloseHandle(handle);
                return Err(error);
            }
            Ok(Self(Arc::new(ProcessTreeInner { handle })))
        }
    }

    fn terminate(&self, _: u32) {
        unsafe {
            TerminateJobObject(self.0.handle, 1);
        }
    }
}

#[cfg(unix)]
struct ProcessTree;

#[cfg(unix)]
impl ProcessTree {
    fn assign(_: &Child) -> io::Result<Self> {
        Ok(Self)
    }

    fn terminate(&self, pid: u32) {
        // `setpgid(0, 0)` in pre_exec makes the child PID its process-group ID.
        unsafe {
            libc::kill(-(pid as i32), libc::SIGKILL);
        }
    }
}

#[cfg(all(not(windows), not(unix)))]
struct ProcessTree;

#[cfg(all(not(windows), not(unix)))]
impl ProcessTree {
    fn assign(_: &Child) -> io::Result<Self> {
        Ok(Self)
    }

    fn terminate(&self, _: u32) {
        // This target has only a direct-child guarantee until a native tree API is added.
    }
}
