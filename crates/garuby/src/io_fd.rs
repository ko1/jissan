//! The system calls of IO (docs/io.md 9, docs/unsafe.md IO1..): numbers and byte slices in, numbers and `errno` out.
//!
//! A descriptor is a plain number here, as in CRuby: two IOs on one descriptor are a program that is right
//! (`IO.new(f.fileno)`), which `OwnedFd` is not made for.  A number that is not open gives EBADF.

use std::ffi::{CStr, c_char, c_int, c_long};
use std::fs::File;
use std::io::{Error, Read, Result, Write};
use std::mem::ManuallyDrop;
use std::os::fd::FromRawFd;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct TimeSpec {
    pub sec: i64,
    pub nsec: i64,
}
impl TimeSpec {
    /// Of `utimensat`: now.
    pub const NOW: TimeSpec = TimeSpec { sec: 0, nsec: (1 << 30) - 1 };
}

// IO1: libc, through std's link to it (Linux's layouts and numbers, x86-64 and arm64).
unsafe extern "C" {
    fn open(path: *const c_char, flags: c_int, ...) -> c_int;
    fn close(fd: c_int) -> c_int;
    fn lseek(fd: c_int, off: i64, whence: c_int) -> i64;
    fn dup3(from: c_int, to: c_int, flags: c_int) -> c_int;
    fn fcntl(fd: c_int, cmd: c_int, ...) -> c_int;
    fn ioctl(fd: c_int, req: u64, ...) -> c_int;
    fn pipe2(fds: *mut [c_int; 2], flags: c_int) -> c_int;
    fn flock(fd: c_int, op: c_int) -> c_int;
    fn mkfifo(path: *const c_char, mode: u32) -> c_int;
    fn umask(mode: u32) -> u32;
    fn shutdown(fd: c_int, how: c_int) -> c_int;
    fn utimensat(dir: c_int, path: *const c_char, times: *const [TimeSpec; 2], flags: c_int) -> c_int;
    fn faccessat(dir: c_int, path: *const c_char, mode: c_int, flags: c_int) -> c_int;
    fn waitpid(pid: c_int, status: *mut c_int, options: c_int) -> c_int;
    fn syscall(n: c_long, ...) -> c_long;
    fn pthread_kill(thread: std::os::unix::thread::RawPthread, sig: c_int) -> c_int;
}

pub const EBADF: i32 = 9;
pub const EINTR: i32 = 4;
pub const EAGAIN: i32 = 11;
pub const EINVAL: i32 = 22;
pub const O_ACCMODE: i32 = 3;
pub const O_NONBLOCK: i32 = 0o4000;
pub const O_APPEND: i32 = 0o2000;
pub const O_CLOEXEC: i32 = 0o2000000;
const AT_FDCWD: c_int = -100;
const AT_SYMLINK_NOFOLLOW: c_int = 0x100;
const AT_EACCESS: c_int = 0x200;
const F_GETFD: c_int = 1;
const F_SETFD: c_int = 2;
const F_GETFL: c_int = 3;
const F_SETFL: c_int = 4;
const F_DUPFD_CLOEXEC: c_int = 1030;

fn done(r: c_int) -> Result<c_int> { if r < 0 { Err(Error::last_os_error()) } else { Ok(r) } }

/// The open descriptor `fd` as a `File` for one call, which does not close it.
fn lend<R>(fd: i32, f: impl FnOnce(&File) -> Result<R>) -> Result<R> {
    if fd < 0 {
        return Err(Error::from_raw_os_error(EBADF));
    }
    // unsafe IO2: `ManuallyDrop`: nothing is owned or closed here.  A number that is not open (any more) is what the
    // system call says EBADF of; the reads and writes go through `&File`, by the kernel's checks.
    let file = ManuallyDrop::new(unsafe { File::from_raw_fd(fd) });
    f(&file)
}

pub fn read(fd: i32, buf: &mut [u8]) -> Result<usize> { lend(fd, |mut f| f.read(buf)) }
pub fn write(fd: i32, buf: &[u8]) -> Result<usize> { lend(fd, |mut f| f.write(buf)) }
pub fn pread(fd: i32, buf: &mut [u8], at: u64) -> Result<usize> { lend(fd, |f| std::os::unix::fs::FileExt::read_at(f, buf, at)) }
pub fn pwrite(fd: i32, buf: &[u8], at: u64) -> Result<usize> { lend(fd, |f| std::os::unix::fs::FileExt::write_at(f, buf, at)) }
pub fn stat(fd: i32) -> Result<std::fs::Metadata> { lend(fd, |f| f.metadata()) }
pub fn truncate(fd: i32, len: u64) -> Result<()> { lend(fd, |f| f.set_len(len)) }
pub fn sync(fd: i32, data_only: bool) -> Result<()> { lend(fd, |f| if data_only { f.sync_data() } else { f.sync_all() }) }
pub fn chmod(fd: i32, mode: u32) -> Result<()> { lend(fd, |f| f.set_permissions(std::os::unix::fs::PermissionsExt::from_mode(mode))) }
pub fn chown(fd: i32, uid: Option<u32>, gid: Option<u32>) -> Result<()> { lend(fd, |f| std::os::unix::fs::fchown(f, uid, gid)) }
pub fn is_tty(fd: i32) -> bool { lend(fd, |f| Ok(std::io::IsTerminal::is_terminal(f))).unwrap_or(false) }

/// `open(2)`; O_CLOEXEC is added.
pub fn open_path(path: &CStr, flags: i32, mode: u32) -> Result<i32> {
    // unsafe IO3: `path` is a C string that outlives the call; the third argument is what `open` reads with O_CREAT.
    done(unsafe { open(path.as_ptr(), flags | O_CLOEXEC, mode) })
}

pub fn close_fd(fd: i32) -> Result<()> {
    // unsafe IO4: a number.  Who still has it gets EBADF, or the file that has the number next: the program's own error,
    // as in CRuby (std's `OwnedFd`s are never handed out by garuby).
    done(unsafe { close(fd) }).map(|_| ())
}

pub fn seek(fd: i32, off: i64, whence: i32) -> Result<i64> {
    // unsafe IO5: numbers.
    let r = unsafe { lseek(fd, off, whence) };
    if r < 0 { Err(Error::last_os_error()) } else { Ok(r) }
}

/// `to` becomes what `from` is (reopen).
pub fn dup_to(from: i32, to: i32, cloexec: bool) -> Result<()> {
    // unsafe IO6: numbers.
    done(unsafe { dup3(from, to, if cloexec { O_CLOEXEC } else { 0 }) }).map(|_| ())
}

fn control(fd: i32, cmd: c_int, arg: c_long) -> Result<i32> {
    // unsafe IO7: only for commands whose argument is a number (the callers below; `fcntl` of the program checks it).
    done(unsafe { fcntl(fd, cmd, arg) })
}
pub fn is_open(fd: i32) -> bool { control(fd, 1, 0).is_ok() }
pub fn dup_fd(fd: i32) -> Result<i32> { dup_fd_from(fd, 3) }
/// The lowest free number from `least` on.
pub fn dup_fd_from(fd: i32, least: i32) -> Result<i32> { control(fd, F_DUPFD_CLOEXEC, least as c_long) }
pub fn status_flags(fd: i32) -> Result<i32> { control(fd, F_GETFL, 0) }
pub fn cloexec(fd: i32) -> Result<bool> { control(fd, F_GETFD, 0).map(|f| f & 1 != 0) }
pub fn set_cloexec(fd: i32, on: bool) -> Result<()> { control(fd, F_SETFD, on as c_long).map(|_| ()) }
pub fn set_nonblock(fd: i32, on: bool) -> Result<()> {
    let f = status_flags(fd)?;
    let to = if on { f | O_NONBLOCK } else { f & !O_NONBLOCK };
    if f == to { Ok(()) } else { control(fd, F_SETFL, to as c_long).map(|_| ()) }
}
/// `IO#fcntl` with a number; None: a command that takes a pointer.
pub fn user_fcntl(fd: i32, cmd: i32, arg: i64) -> Option<Result<i32>> {
    const NUMBERS: [i32; 16] = [0, 1, 2, 3, 4, 8, 9, 10, 11, 1024, 1025, 1026, 1030, 1031, 1032, 1034];
    NUMBERS.contains(&cmd).then(|| control(fd, cmd, arg))
}
/// `IO#ioctl` with a buffer: the bytes are what the call reads and writes.  `len`: how much it may touch.
pub fn user_ioctl(fd: i32, req: u64, buf: &mut [u8]) -> Result<i32> {
    // unsafe IO8: `buf` has 256 bytes past what the program gave (the caller), as CRuby's (IOCPARM_LEN, at least 256);
    // a request that writes more is the program's error there too.
    done(unsafe { ioctl(fd, req as _, buf.as_mut_ptr()) })
}
pub fn user_ioctl_num(fd: i32, req: u64, arg: i64) -> Result<i32> {
    // unsafe IO8: as above, with a number.
    done(unsafe { ioctl(fd, req as _, arg) })
}

/// Both ends close at exec; blocking.
pub fn pipe() -> Result<(i32, i32)> {
    let mut fds = [-1; 2];
    // unsafe IO9: two ints of our own.
    done(unsafe { pipe2(&mut fds, O_CLOEXEC) }).map(|_| (fds[0], fds[1]))
}

pub fn lock(fd: i32, op: i32) -> Result<()> {
    // unsafe IO10: numbers.
    done(unsafe { flock(fd, op) }).map(|_| ())
}

/// Ends one direction of a socket (0: reading, 1: writing): the other side sees the end of the data.
pub fn end_direction(fd: i32, write: bool) -> Result<()> {
    // unsafe IO5: numbers.
    done(unsafe { shutdown(fd, write as c_int) }).map(|_| ())
}

pub fn make_fifo(path: &CStr, mode: u32) -> Result<()> {
    // unsafe IO3: as `open_path`.
    done(unsafe { mkfifo(path.as_ptr(), mode) }).map(|_| ())
}

/// Sets the mask; what it was.
pub fn set_umask(mode: u32) -> u32 {
    // unsafe IO11: a number; it cannot fail.
    unsafe { umask(mode) }
}

/// `follow`: the file a symbolic link leads to.
pub fn set_times(path: &CStr, times: &[TimeSpec; 2], follow: bool) -> Result<()> {
    // unsafe IO3: as `open_path`, and two structs of libc's layout.
    done(unsafe { utimensat(AT_FDCWD, path.as_ptr(), times, if follow { 0 } else { AT_SYMLINK_NOFOLLOW }) }).map(|_| ())
}

/// May this process read (4), write (2), execute (1) `path`?  `real`: by the real ids.
pub fn access(path: &CStr, mode: i32, real: bool) -> bool {
    // unsafe IO3: as `open_path`.
    unsafe { faccessat(AT_FDCWD, path.as_ptr(), mode, if real { 0 } else { AT_EACCESS }) == 0 }
}

/// `waitpid(2)`: (the child, its raw status); (0, 0) with WNOHANG while none ended.
pub fn wait_child(pid: i32, options: i32) -> Result<(i32, i32)> {
    let mut status = 0;
    // unsafe IO9: an int of our own.
    done(unsafe { waitpid(pid, &mut status, options) }).map(|p| (p, status))
}

/// A descriptor that is readable once the process ended (Linux 5.3).
pub fn pid_fd(pid: i32) -> Result<i32> {
    const PIDFD_OPEN: c_long = 434;
    // unsafe IO12: the call takes two numbers (the same number on every architecture).
    done(unsafe { syscall(PIDFD_OPEN, pid as c_long, 0 as c_long) } as c_int)
}

/// Ends the system call that the thread waits in (`signal_os::KICK`, whose handler does nothing).
pub fn kick<T>(t: &std::thread::JoinHandle<T>) {
    // unsafe IO13: the handle is there, so the thread was not joined: its id is valid.
    unsafe { pthread_kill(std::os::unix::thread::JoinHandleExt::as_pthread_t(t), crate::signal_os::KICK) };
}

/// For the child of a `spawn`, between fork and exec: (its number, the parent's descriptor) in order; the mask.
/// `Command::pre_exec`'s contract: only system calls, no allocation, no lock.
pub fn in_child(cmd: &mut std::process::Command, fds: Vec<(i32, Option<i32>)>, mask: Option<u32>) {
    use std::os::unix::process::CommandExt;
    if fds.is_empty() && mask.is_none() {
        return;
    }
    // unsafe IO14: the closure owns what it reads (made before the fork) and makes system calls only.
    unsafe {
        cmd.pre_exec(move || {
            for &(to, from) in &fds {
                match from {
                    // (dup2 of a number to itself would leave it closing at exec)
                    Some(f) if f == to => set_cloexec(to, false)?,
                    Some(f) => dup_to(f, to, false)?,
                    None => _ = close_fd(to),
                }
            }
            if let Some(m) = mask {
                set_umask(m);
            }
            Ok(())
        })
    };
}
