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
