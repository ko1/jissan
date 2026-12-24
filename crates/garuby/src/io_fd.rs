//! The one place an fd number the program names becomes a `File` (docs/unsafe.md, IO1).

use std::fs::File;
use std::os::fd::{FromRawFd, OwnedFd};

/// A `File` on the open fd `fd`, which it owns from now on (`IO.new(fd)` and `File.new(fd)`; with
/// `autoclose: false` the `IoData`'s drop gives it back without closing).  `None` if `fd` is not open.
pub fn file_from_fd(fd: i64) -> Option<File> {
    let fd = i32::try_from(fd).ok().filter(|&f| f >= 0)?;
    std::fs::symlink_metadata(format!("/proc/self/fd/{fd}")).ok()?;
    // unsafe IO1: `fd` is open (the /proc entry exists).  Two owners of one fd (`IO.new(f.fileno)`)
    // are CRuby's too: the second close fails with EBADF, ignored.
    Some(File::from(unsafe { OwnedFd::from_raw_fd(fd) }))
}

#[repr(C)]
struct PollFd {
    fd: i32,
    events: i16,
    revents: i16,
}

unsafe extern "C" {
    fn poll(fds: *mut PollFd, n: u64, ms: i32) -> i32;
    fn mkfifo(path: *const std::ffi::c_char, mode: u32) -> i32;
}

/// `mkfifo(2)`; `path` has no NUL (the caller checked).
pub fn make_fifo(path: &std::ffi::CStr, mode: u32) -> std::io::Result<()> {
    // unsafe IO3: `path` is a NUL-terminated C string that outlives the call.
    if unsafe { mkfifo(path.as_ptr(), mode) } == 0 { Ok(()) } else { Err(std::io::Error::last_os_error()) }
}

/// Whether `fd` is ready for `events` (POLLIN 1, POLLOUT 4) within `ms` milliseconds (-1: wait).
pub fn ready(fd: i32, events: i16, ms: i32) -> bool {
    let mut p = PollFd { fd, events, revents: 0 };
    // unsafe IO2: one valid pollfd on the stack, count 1.
    unsafe { poll(&mut p, 1, ms) > 0 }
}
