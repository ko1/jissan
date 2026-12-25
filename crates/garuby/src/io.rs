//! IO objects: `STDIN` / `STDOUT` / `STDERR`, files, pipes, the ends of `popen` and sockets (docs/io.md).
//!
//! An IO is a heap object of `Kind::Io` that owns an `IoData`: the number of its descriptor, two buffers and what CRuby's
//! `rb_io_t` has besides.  It holds no `Value`.  What reads and writes goes through `Vm::blop_wait` (blop.rs): any
//! signal's handler may run there, close the IO, and collect.  So the functions here take the object's place (`At`), read it
//! again after each wait, and take the buffer out of the `IoData` only for the one system call.

use crate::blop::{ETIMEDOUT, Op};
use crate::builtins::errno_class_of;
use crate::enc::Enc;
use crate::insn::intern;
use crate::io_fd as sys;
use crate::value::{ClassId, Kind, Value};
use crate::encoding::One;
use crate::vm::{Args, Result, Vm, err};
use std::time::{Duration, Instant};

pub const READABLE: u32 = 1;
pub const WRITABLE: u32 = 2;
pub const APPEND: u32 = 4;
pub const SYNC: u32 = 8;
pub const BINMODE: u32 = 16;
pub const AUTOCLOSE: u32 = 32;
pub const CLOSED: u32 = 64;
pub const INITED: u32 = 128;
pub const TTY: u32 = 256;
/// The descriptor blocks and is no file: it is asked (`poll`) before a call.
const ASK: u32 = 512;
/// `STDIN`, `STDOUT`, `STDERR` as the program started with them: `inspect` says IO.
pub const STD: u32 = 1024;
/// Reading, "\r\n" and "\r" are "\n"; writing, "\n" is "\r\n".
pub const UNIVERSAL: u32 = 2048;
pub const CRLF: u32 = 4096;
/// Unread data cannot be given back to the descriptor (a pipe).
const NO_SEEK: u32 = 16384;
/// (`dup`) The child is the other one's too: its end is not taken when this one is collected.
const COPY: u32 = 32768;
/// (UTF-16, UTF-32) The byte order mark is written.
const MARKED: u32 = 65536;
/// It has options of the conversion: the hidden variable `ecopts` (a Hash for `String#encode`).
const OPTIONS: u32 = 131072;
/// Writing, "\n" is "\r".
const CR: u32 = 262144;
/// `xml: :text`: what `OPTIONS` does to a text that stays in its encoding.
const XML: u32 = 524288;
/// Of a socket: `do_not_reverse_lookup`, and the family once it was asked for (ext/socket's FMODE_*).
const NO_LOOKUP: u32 = 1 << 24;
const UNIX: u32 = 1 << 21;
const INET: u32 = 1 << 22;
const INET6: u32 = 1 << 23;

/// CRuby's IO_RBUF_CAPA_MIN and IO_WBUF_CAPA_MIN.  Seen by who shares the descriptor.
const BUF: usize = 8192;

pub struct IoData {
    /// -1: none (closed, or not initialized).
    pub fd: i32,
    /// The write end of a `popen` in both directions, or -1.
    pub wfd: i32,
    pub mode: u32,
    rbuf: Vec<u8>,
    rpos: usize,
    /// Text that was converted already (CRuby's cbuf): what the character operations of a `converting` IO read.
    cbuf: Vec<u8>,
    cpos: usize,
    /// What the byte order mark said (of UTF-16, UTF-32).
    order: Option<Enc>,
    /// The text of an internal encoding UTF-16 or UTF-32 has its byte order mark (it is big endian).
    marked: bool,
    wbuf: Vec<u8>,
    /// A Thread reads, or writes `wbuf` or a String (its index and 1; 0: none): others that would do the same wait for it.
    /// The buffer is with the operation meanwhile: the others do not see what is read for this one, as in CRuby.
    reader: u32,
    writer: u32,
    /// A Thread closes it (its index and 1), and waits for the writer to give up.
    closer: u32,
    /// How many bytes were ever put into `wbuf`.
    put: u64,
    pub lineno: i64,
    pub path: Option<Vec<u8>>,
    /// The child of a `popen`, or 0.
    pub pid: i32,
    pub ext: Option<Enc>,
    /// What is read is converted to this from `ext`.
    pub int: Option<Enc>,
    pub timeout: Option<Duration>,
}

impl Default for IoData {
    fn default() -> Self {
        IoData { fd: -1, wfd: -1, mode: 0, rbuf: Vec::new(), rpos: 0, cbuf: Vec::new(), cpos: 0, order: None, marked: false, wbuf: Vec::new(), reader: 0, writer: 0, closer: 0, put: 0, lineno: 0, path: None, pid: 0, ext: None, int: None, timeout: None }
    }
}

/// Children whose IO was collected: their ends are to be taken (`reap`).
static ORPHANS: std::sync::Mutex<Vec<i32>> = std::sync::Mutex::new(Vec::new());

pub(crate) fn orphan(pid: i32) {
    if let Ok(mut o) = ORPHANS.lock() {
        o.push(pid);
    }
}

/// Takes the ends of the children that nobody waits for.
pub(crate) fn reap() {
    if let Ok(mut o) = ORPHANS.lock() {
        o.retain(|&p| matches!(sys::wait_child(p, WNOHANG), Ok((0, _))));
    }
}

const WNOHANG: i32 = 1;

/// The collector drops what it did not copy: the IO is closed, as by CRuby's finalizer.
impl Drop for IoData {
    fn drop(&mut self) {
        self.flush_now();
        let _ = self.close_fds();
        if self.pid != 0 && !self.is(COPY) {
            orphan(self.pid);
        }
    }
}

impl IoData {
    /// An IO on the open descriptor `fd`.
    pub fn on(fd: i32, mode: u32, path: Option<Vec<u8>>) -> IoData {
        let mut d = IoData::default();
        (d.fd, d.mode, d.path) = (fd, mode | INITED, path);
        d.look();
        d
    }

    /// What the descriptor is (again: its flags may have been changed).
    pub fn look(&mut self) {
        self.mode &= !(ASK | TTY);
        use std::os::unix::fs::FileTypeExt;
        let t = sys::stat(self.fd).map(|m| m.file_type());
        if t.as_ref().is_ok_and(|t| t.is_file() || t.is_dir()) {
            return;
        }
        if !sys::status_flags(self.fd).is_ok_and(|f| f & sys::O_NONBLOCK != 0) {
            self.mode |= ASK;
        }
        if t.is_ok_and(|t| t.is_char_device()) && sys::is_tty(self.fd) {
            self.mode |= TTY;
        }
    }

    pub fn is(&self, bit: u32) -> bool { self.mode & bit != 0 }
    pub fn set(&mut self, bit: u32, on: bool) { self.mode = if on { self.mode | bit } else { self.mode & !bit } }

    pub fn unread(&self) -> usize { self.rbuf.len() - self.rpos }
    /// There is something to read without a system call.
    fn waiting(&self) -> usize { self.unread() + self.converted() }
    fn ahead(&self) -> &[u8] { &self.rbuf[self.rpos..] }
    pub fn bytes(&self) -> usize { self.rbuf.capacity() + self.wbuf.capacity() }

    fn take(&mut self, n: usize) -> Vec<u8> {
        let b = self.rbuf[self.rpos..self.rpos + n].to_vec();
        self.rpos += n;
        if self.rpos == self.rbuf.len() {
            self.rbuf.clear();
            self.rpos = 0;
        }
        b
    }

    pub fn unget(&mut self, bytes: &[u8]) {
        if self.rpos >= bytes.len() {
            self.rpos -= bytes.len();
            self.rbuf[self.rpos..self.rpos + bytes.len()].copy_from_slice(bytes);
        } else {
            self.rbuf.splice(..self.rpos, bytes.iter().copied());
            self.rpos = 0;
        }
    }

    fn wfd(&self) -> i32 { if self.wfd >= 0 { self.wfd } else { self.fd } }

    /// Gives the unread data back to the descriptor, which goes to where the program is (CRuby's io_unread).
    /// `discard`: it is gone also if there is no such place (what `ungetc` put before the start of the file).
    fn give_back(&mut self, discard: bool) {
        if self.unread() == 0 || self.is(NO_SEEK) {
            return;
        }
        match sys::seek(self.fd, -(self.unread() as i64), 1) {
            Ok(_) => self.drop_ahead(),
            Err(e) if e.raw_os_error() == Some(29) => self.set(NO_SEEK, true),
            Err(_) if discard => self.drop_ahead(),
            Err(_) => {}
        }
    }

    fn drop_ahead(&mut self) {
        self.rbuf.clear();
        self.rpos = 0;
        self.drop_text();
    }

    fn drop_text(&mut self) {
        self.cbuf.clear();
        self.cpos = 0;
        self.order = None;
        self.marked = false;
    }

    /// Its characters are not the bytes that are read (CRuby's NEED_READCONV).
    fn converting(&self) -> bool { self.is(UNIVERSAL) || self.int.is_some() && self.ext != Some(Enc::BINARY) }
    fn converted(&self) -> usize { self.cbuf.len() - self.cpos }

    /// What the character operations read: `text` = `converting`.
    fn text(&self, text: bool) -> &[u8] { if text { &self.cbuf[self.cpos..] } else { self.ahead() } }
    fn take_text(&mut self, text: bool, n: usize) -> Vec<u8> {
        if !text {
            return self.take(n);
        }
        let b = self.cbuf[self.cpos..self.cpos + n].to_vec();
        self.cpos += n;
        if self.cpos == self.cbuf.len() {
            self.cbuf.clear();
            self.cpos = 0;
        }
        b
    }

    /// Writes the buffer out where no handler may run (a collection, the end of the program): errors are not told.
    pub fn flush_now(&mut self) {
        let mut at = 0;
        // (a pipe that is full: its reader may be this program.  CRuby's do not block, and lose it too)
        let pipe = self.is(ASK) && self.path.is_none();
        while at < self.wbuf.len() {
            let end = if pipe { self.wbuf.len().min(at + crate::blop::WRITE_CHUNK) } else { self.wbuf.len() };
            if pipe && crate::signal_os::poll(&mut [crate::signal_os::PollFd::new(self.wfd(), crate::signal_os::POLLOUT)], Some(std::time::Duration::ZERO), true) == 0 {
                break;
            }
            match sys::write(self.wfd(), &self.wbuf[at..end]) {
                Ok(n) => at += n,
                Err(e) if e.raw_os_error() == Some(sys::EINTR) => {}
                Err(_) => break,
            }
        }
        self.wbuf.clear();
    }

    /// Closes the descriptors, but for one that is someone else's (`autoclose: false`) and 0 to 2, as CRuby.
    fn close_fds(&mut self) -> std::io::Result<()> {
        let mut r = Ok(());
        for fd in [std::mem::replace(&mut self.wfd, -1), std::mem::replace(&mut self.fd, -1)] {
            if fd > 2 && self.is(AUTOCLOSE) {
                r = r.and(sys::close_fd(fd));
            }
        }
        r
    }
}

/// Where the IO is: a register, or a root.  The collector moves the object.
#[derive(Clone, Copy)]
pub enum At {
    Reg(usize),
    Root(usize),
}

pub(crate) fn strerror(n: i64) -> String {
    let s = std::io::Error::from_raw_os_error(n as i32).to_string();
    s.split(" (os error").next().unwrap_or("").to_string()
}

/// `Errno::X` (by `errno`) with CRuby's message: `strerror @ func - detail`.
pub(crate) fn errno_error<T>(vm: &mut Vm, n: i64, func: Option<&str>, detail: Option<&[u8]>) -> Result<T> {
    let mut m = strerror(n);
    if let Some(f) = func {
        m += &format!(" @ {f}");
    }
    if let Some(d) = detail {
        m += &format!(" - {}", String::from_utf8_lossy(d));
    }
    match errno_class_of(vm, n) {
        Some(k) => err(k, m),
        None => err(class_named(vm, "SystemCallError"), format!("Unknown error {n} @ {m}")),
    }
}

/// The same of a system call on an IO: only one with a path names them (CRuby's rb_sys_fail_path).
fn call_error<T>(vm: &mut Vm, s: At, n: i32, func: &str) -> Result<T> {
    let d = vm.heap.external::<IoData>(vm.at(s));
    let path = d.and_then(|d| d.path.clone());
    // (uncaught, it ends the program as the signal does: `| head -1`)
    let silent = n == 32 && d.is_some_and(|d| d.is(STD) && d.fd == 1);
    errno_error(vm, n as i64, path.as_ref().map(|_| func), path.as_deref()).map_err(|e| if silent { e.by_signal(13) } else { e })
}

fn no_memory<T>(vm: &Vm) -> Result<T> { err(class_named(vm, "NoMemoryError"), "failed to allocate memory") }

pub(crate) fn io_error<T>(vm: &Vm, msg: &str) -> Result<T> { err(class_named(vm, "IOError"), msg) }

pub(crate) fn class_named(vm: &Vm, name: &str) -> ClassId {
    match vm.classes[ClassId::OBJECT.0 as usize].constants.get(&intern(name)).map(|v| v.kind()) {
        Some(Kind::Class(c)) => c,
        _ => ClassId::STANDARD_ERROR,
    }
}

/// VTIME of the terminal `fd`, if it is raw with a VMIN of 0.
fn raw_time(fd: i32) -> Option<Duration> {
    const TCGETS: u64 = 0x5401;
    // struct termios: four u32 (the last: c_lflag, ICANON 2), c_line, c_cc (VTIME 5, VMIN 6)
    let mut t = [0u8; 256];
    sys::user_ioctl(fd, TCGETS, &mut t).ok()?;
    (t[12] & 2 == 0 && t[17 + 6] == 0).then(|| Duration::from_millis(100 * t[17 + 5] as u64))
}

/// The bits of `mode` that C sees, and sets, as FMODE_*.
const C_MODE: [(u32, i64); 10] = [(READABLE, 1), (WRITABLE, 2), (BINMODE, 4), (SYNC, 8), (TTY, 0x10), (APPEND, 0x40), (NO_LOOKUP, 0x100), (UNIX, 0x20_0000), (INET, 0x40_0000), (INET6, 0x80_0000)];
/// FMODE_EXTERNAL: not AUTOCLOSE.
const C_EXTERNAL: i64 = 0x1_0000;

/// `struct rb_io_t` for C extensions (docs/cext.md 10.1): 0 the descriptor (-1: none), 1 the mode (FMODE_*), 2 how much
/// was read ahead, 3 how much is not written yet, 4 as 2, but only bytes, 5 is it initialized.
pub(crate) fn for_c(vm: &Vm, v: Value, what: i32) -> Option<i64> {
    let d = vm.heap.external::<IoData>(v)?;
    Some(match what {
        0 => if d.is(INITED) && !d.is(CLOSED) { d.fd as i64 } else { -1 },
        1 => C_MODE.iter().filter(|m| d.is(m.0)).map(|m| m.1).sum::<i64>() | if d.wfd >= 0 { 0x20 } else { 0 } | if d.is(AUTOCLOSE) { 0 } else { C_EXTERNAL },
        3 => d.wbuf.len() as i64,
        4 => d.unread() as i64,
        5 => d.is(INITED) as i64,
        _ => d.waiting() as i64,
    })
}

/// What C wrote there: 0 the descriptor is `n` (it is the IO's to close), 1 the bits `n` of the mode are the other way,
/// 2 `n` bytes of what was read ahead are taken; 3: the IO is new and has no descriptor yet (`MakeOpenFile`).
pub(crate) fn from_c(vm: &mut Vm, v: Value, what: i32, n: i64) {
    let Some(d) = vm.heap.external_mut::<IoData>(v) else { return };
    match what {
        0 => {
            d.fd = n as i32;
            d.set(CLOSED, n < 0);
            if n >= 0 {
                d.look();
            }
        }
        1 => {
            d.mode ^= C_MODE.iter().filter(|m| n & m.1 != 0).map(|m| m.0).sum::<u32>();
            if n & C_EXTERNAL != 0 {
                d.mode ^= AUTOCLOSE;
            }
        }
        2 => _ = d.take((n.max(0) as usize).min(d.unread())),
        _ => {
            *d = IoData::default();
            d.mode = INITED | CLOSED | AUTOCLOSE;
        }
    }
}

pub(crate) fn set_path_from_c(vm: &mut Vm, v: Value, path: Option<Vec<u8>>) {
    if let Some(d) = vm.heap.external_mut::<IoData>(v) {
        d.path = path;
    }
}

/// 0 the path, or nil, 1 the bytes that were read ahead.
pub(crate) fn string_for_c(vm: &mut Vm, v: Value, what: i32) -> Value {
    let Some(d) = vm.heap.external::<IoData>(v) else { return Value::NIL };
    let b = if what == 0 { d.path.clone() } else { Some(d.ahead().to_vec()) };
    str_or_nil(vm, b)
}

/// Waits for descriptors, for at most `usec` (negative: for ever): what is there of each, or nil.
pub(crate) fn poll_for_c(vm: &mut Vm, fds: Vec<crate::signal_os::PollFd>, usec: i64, top: usize) -> Result {
    let deadline = u64::try_from(usec).ok().map(|t| Instant::now() + Duration::from_micros(t));
    let (op, r) = vm.blop_wait(Op::Poll(fds), deadline, top)?;
    let Op::Poll(fds) = op else { unreachable!("the operation given") };
    match r {
        Ok(0) => Ok(Value::NIL),
        Ok(_) => {
            let r = fds.iter().map(|f| fix(f.revents() as i64)).collect();
            Ok(vm.new_array(r))
        }
        Err(sys::EBADF) => io_error(vm, "stream closed in another thread"),
        Err(e) => errno_error(vm, e as i64, None, None),
    }
}

/// The data of `v`; an IOError if it is not initialized (`IO.allocate`), closed, or not for `need` (0, `READABLE`, `WRITABLE`).
pub(crate) fn open_io<'a>(vm: &'a mut Vm, v: Value, need: u32) -> Result<&'a mut IoData> {
    let Some(d) = vm.heap.external::<IoData>(v) else {
        return err(ClassId::TYPE_ERROR, format!("wrong argument type {} (expected File)", crate::builtins::operand_name(vm, v)));
    };
    if vm.is_frozen(v) {
        return vm.frozen_error(v);
    }
    let msg = match d.mode {
        m if m & INITED == 0 => "uninitialized stream",
        m if m & CLOSED != 0 => "closed stream",
        m if need & READABLE != 0 && m & READABLE == 0 => "not opened for reading",
        m if need & WRITABLE != 0 && m & WRITABLE == 0 => "not opened for writing",
        _ => return Ok(vm.heap.external_mut::<IoData>(v).unwrap()),
    };
    io_error(vm, msg)
}

impl Args {
    pub fn recv_at(&self) -> At { At::Reg(self.at) }
    pub fn at(&self, i: usize) -> At { At::Reg(self.at + 1 + i) }
}

impl Vm<'_> {
    pub(crate) fn at(&self, s: At) -> Value {
        match s {
            At::Reg(i) => self.ec.regs[i],
            At::Root(i) => self.ec.roots[i],
        }
    }

    fn io(&mut self, s: At, need: u32) -> Result<&mut IoData> {
        let v = self.at(s);
        open_io(self, v, need)
    }

    /// The handlers of a signal that came during a read or a write; the IO may be closed after them.
    fn io_ints(&mut self, s: At, top: usize) -> Result<()> {
        self.check_ints_blocking(top)?;
        if self.heap.external::<IoData>(self.at(s)).is_some_and(|d| d.is(CLOSED)) {
            return io_error(self, "stream closed in another thread");
        }
        Ok(())
    }

    /// To read what the program may have written into the buffer: that is written out first.
    fn io_reads(&mut self, s: At, top: usize) -> Result<&mut IoData> {
        let d = self.io(s, READABLE)?;
        if !d.wbuf.is_empty() && d.wfd < 0 {
            self.io_flush(s, top)?;
        }
        self.io(s, READABLE)
    }

    /// To write where the program is: what was read ahead goes back.
    fn io_writes(&mut self, s: At) -> Result<&mut IoData> {
        let d = self.io(s, WRITABLE)?;
        if d.unread() > 0 && d.wfd < 0 {
            d.give_back(true);
        }
        Ok(d)
    }

    fn io_timed_out<T>(&mut self, top: usize) -> Result<T> {
        crate::stdio::load_io(self, top)?;
        let io = class_named(self, "IO");
        let c = crate::builtins::const_class(self, io, "TimeoutError").unwrap_or(ClassId::STANDARD_ERROR);
        err(c, "Blocking operation timed out!")
    }

    /// This Thread reads (`READABLE`) or writes `s`: false: it did already (a handler in the middle of it).  Until another
    /// that does ends, it waits: true with the second.
    fn io_hold(&mut self, s: At, side: u32, top: usize) -> Result<(bool, bool)> {
        let me = self.threads.current() as u32 + 1;
        let mut waited = false;
        loop {
            let v = self.at(s);
            let Some(d) = self.heap.external_mut::<IoData>(v) else { return Ok((false, waited)) };
            if d.closed_by_another(me) {
                return io_error(self, "stream closed in another thread");
            }
            let slot = if side == READABLE { &mut d.reader } else { &mut d.writer };
            if *slot == 0 || *slot == me {
                return Ok((std::mem::replace(slot, me) == 0, waited));
            }
            waited = true;
            let end = d.timeout.map(|t| Instant::now() + t);
            self.wait_on(crate::vm::thread::On::Io, v, end, top)?;
            self.io(s, side)?;
        }
    }

    fn io_let_go(&mut self, s: At, side: u32) {
        let v = self.at(s);
        if let Some(d) = self.heap.external_mut::<IoData>(v) {
            *(if side == READABLE { &mut d.reader } else { &mut d.writer }) = 0;
        }
        self.wake_io(v);
    }

    /// One read of at most `n` bytes after the unread ones: how many came; 0: the end.
    fn io_fill(&mut self, s: At, n: usize, func: &str, top: usize) -> Result<usize> {
        let (first, waited) = self.io_hold(s, READABLE, top)?;
        // (what the other one read may be enough)
        let there = if waited { self.io(s, READABLE).map_or(0, |d| d.unread()) } else { 0 };
        let r = if there > 0 { Ok(there) } else { self.io_fill_held(s, n, func, top) };
        if first {
            self.io_let_go(s, READABLE);
        }
        r
    }

    fn io_fill_held(&mut self, s: At, n: usize, func: &str, top: usize) -> Result<usize> {
        // (the other side may wait for what is not written yet)
        if !self.io(s, READABLE)?.wbuf.is_empty() {
            self.io_flush(s, top)?;
        }
        let me = self.threads.current() as u32 + 1;
        loop {
            let d = self.io(s, READABLE)?;
            if d.closed_by_another(me) {
                return io_error(self, "stream closed in another thread");
            }
            // (before the buffer goes: `rpos` is of what is left here)
            d.rbuf.drain(..d.rpos);
            d.rpos = 0;
            let (fd, ask, deadline) = (d.fd, d.is(ASK), d.timeout.map(|t| Instant::now() + t));
            // A raw terminal with VMIN 0 says itself how long to wait: then there is nothing (read(2) gives 0).
            let ends = if d.is(TTY) { raw_time(fd).map(|t| Instant::now() + t) } else { None };
            let by_itself = ends.is_some_and(|e| deadline.is_none_or(|d| e <= d));
            let deadline = if by_itself { ends } else { deadline };
            if d.rbuf.try_reserve_exact(n).is_err() {
                return no_memory(self);
            }
            let mut buf = std::mem::take(&mut d.rbuf);
            let at = buf.len();
            buf.resize(at + n, 0);
            let (op, r) = self.blop_wait(Op::Read { fd, buf, at, ask }, deadline, top)?;
            let Op::Read { mut buf, .. } = op else { unreachable!("the operation given") };
            buf.truncate(at + r.unwrap_or(0));
            let io = self.at(s);
            let d = self.heap.external_mut::<IoData>(io).expect("an IO");
            // (another Thread put something back meanwhile, `ungetbyte`: behind what was there, before what came)
            let back = d.rbuf.split_off(d.rpos);
            buf.splice(at..at, back);
            (d.rbuf, d.rpos) = (buf, 0);
            match r {
                Ok(k) => return Ok(k),
                Err(sys::EBADF) if d.is(CLOSED) || d.closer != 0 => return io_error(self, "stream closed in another thread"),
                Err(sys::EINTR) => self.io_ints(s, top)?,
                Err(ETIMEDOUT) if by_itself => return Ok(0),
                Err(ETIMEDOUT) => return self.io_timed_out(top),
                Err(e) if func == "io_fillbuf" => {
                    let detail = [format!("fd:{fd} ").as_bytes(), d.path.as_deref().unwrap_or(b"")].concat();
                    return errno_error(self, e as i64, Some(func), Some(&detail));
                }
                Err(e) => return call_error(self, s, e, func),
            }
        }
    }

    /// Writes the buffer out.  What an error or a handler's exception leaves unwritten stays in it.
    pub(crate) fn io_flush(&mut self, s: At, top: usize) -> Result<()> { self.io_flush_as(s, "rb_sys_fail_on_write", top)? }

    /// The inner result is the system's, the outer a handler's exception.
    fn io_flush_as(&mut self, s: At, func: &str, top: usize) -> Result<Result<()>> {
        let v = self.at(s);
        if self.heap.external::<IoData>(v).is_some_and(|d| d.wbuf.is_empty() && d.writer == 0) {
            return Ok(Ok(()));
        }
        let (first, _) = self.io_hold(s, WRITABLE, top)?;
        let r = self.io_flush_held(s, func, top);
        if first {
            self.io_let_go(s, WRITABLE);
        }
        r
    }

    fn io_flush_held(&mut self, s: At, func: &str, top: usize) -> Result<Result<()>> {
        let me = self.threads.current() as u32 + 1;
        loop {
            let v = self.at(s);
            let d = self.heap.external_mut::<IoData>(v).expect("an IO");
            if d.wbuf.is_empty() {
                return Ok(Ok(()));
            }
            if d.closed_by_another(me) {
                return Ok(io_error(self, "stream closed in another thread"));
            }
            let buf = std::mem::take(&mut d.wbuf);
            let op = Op::Write { fd: d.wfd(), buf, at: 0, ask: d.is(ASK) };
            let deadline = d.timeout.map(|t| Instant::now() + t);
            let (op, r) = self.blop_wait(op, deadline, top)?;
            let Op::Write { mut buf, .. } = op else { unreachable!("the operation given") };
            buf.drain(..r.unwrap_or(0));
            let v = self.at(s);
            // (another Thread may have put more there)
            let d = self.heap.external_mut::<IoData>(v).expect("an IO");
            buf.append(&mut d.wbuf);
            d.wbuf = buf;
            let closed = d.is(CLOSED) || d.closer != 0;
            match r {
                Err(sys::EBADF) if closed => return Ok(io_error(self, "stream closed in another thread")),
                Ok(_) => {}
                Err(sys::EINTR) => self.io_ints(s, top)?,
                Err(ETIMEDOUT) => return Ok(self.io_timed_out(top)),
                Err(e) => return Ok(call_error(self, s, e, func)),
            }
        }
    }

    /// Writes `buf` without the IO's buffer (which is empty): all of it, or what one write(2) takes.
    fn io_write_through(&mut self, s: At, buf: Vec<u8>, once: bool, func: &str, top: usize) -> Result<usize> {
        let (first, _) = self.io_hold(s, WRITABLE, top)?;
        let r = self.io_write_held(s, buf, once, func, top);
        if first {
            self.io_let_go(s, WRITABLE);
        }
        r
    }

    fn io_write_held(&mut self, s: At, mut buf: Vec<u8>, once: bool, func: &str, top: usize) -> Result<usize> {
        let me = self.threads.current() as u32 + 1;
        let mut at = 0;
        while at < buf.len() {
            let d = self.io(s, WRITABLE)?;
            if d.closed_by_another(me) {
                return io_error(self, "stream closed in another thread");
            }
            let op = Op::Write { fd: d.wfd(), buf, at, ask: d.is(ASK) };
            let deadline = d.timeout.map(|t| Instant::now() + t);
            let (op, r) = self.blop_wait(op, deadline, top)?;
            let Op::Write { buf: b, .. } = op else { unreachable!("the operation given") };
            buf = b;
            match r {
                Ok(n) => at += n,
                Err(sys::EBADF) if self.heap.external::<IoData>(self.at(s)).is_some_and(|d| d.is(CLOSED) || d.closer != 0) => return io_error(self, "stream closed in another thread"),
                Err(sys::EINTR) => {
                    self.io_ints(s, top)?;
                    continue;
                }
                Err(ETIMEDOUT) => return self.io_timed_out(top),
                Err(e) => return call_error(self, s, e, func),
            }
            if once {
                break;
            }
        }
        Ok(at)
    }

    /// Writes `bytes`, as CRuby's io_binwrite: into the buffer, if they fit.
    pub(crate) fn io_write(&mut self, s: At, bytes: &[u8], top: usize) -> Result<()> {
        let d = self.io_writes(s)?;
        let crlf: Vec<u8>;
        let bytes = if d.is(CRLF) && bytes.contains(&b'\n') {
            crlf = bytes.split_inclusive(|&c| c == b'\n').flat_map(|l| l.strip_suffix(b"\n").map_or([l, b""], |l| [l, b"\r\n"])).flatten().copied().collect();
            &crlf[..]
        } else if d.is(CR) && bytes.contains(&b'\n') {
            crlf = bytes.iter().map(|&c| if c == b'\n' { b'\r' } else { c }).collect();
            &crlf[..]
        } else {
            bytes
        };
        if !d.is(SYNC | TTY) {
            if d.wbuf.len() + bytes.len() < BUF {
                d.wbuf.extend_from_slice(bytes);
                d.put += bytes.len() as u64;
                return Ok(());
            }
            let had = d.wbuf.len();
            d.wbuf.extend_from_slice(bytes);
            d.put += bytes.len() as u64;
            let (all, put) = (d.wbuf.len(), d.put);
            let r = self.io_flush_as(s, "rb_sys_fail_on_write", top)?;
            if r.is_err() {
                // (these bytes are gone, as in CRuby, which does not put them into the buffer; those that were there stay)
                let v = self.at(s);
                let d = self.heap.external_mut::<IoData>(v).expect("an IO");
                // (what other Threads, or handlers, put behind them stays too)
                let written = (all + (d.put - put) as usize).saturating_sub(d.wbuf.len());
                if written < all {
                    d.wbuf.drain(had.saturating_sub(written)..all - written);
                }
            }
            return r;
        }
        // (on the stack until here; the operation owns what it writes)
        let bytes = bytes.to_vec();
        self.io_flush(s, top)?;
        self.io_write_through(s, bytes, false, "rb_sys_fail_on_write", top)?;
        Ok(())
    }

    /// Writes `v.to_s`, in the IO's external encoding: the bytes written.
    pub(crate) fn io_write_value(&mut self, s: At, v: Value, top: usize) -> Result<usize> {
        let mut x = crate::builtins::to_s(self, v, top)?;
        if !self.is_frozen(self.at(s)) && self.io_append(s, x, None) {
            return Ok(self.string_bytes(x).unwrap_or(&[]).len());
        }
        let d = self.io(s, WRITABLE)?;
        let (options, xml) = (d.is(OPTIONS), d.is(XML) && d.ext.is_none());
        if xml {
            let t = self.str(x).expect("a String");
            let (b, e) = (t.b.iter().flat_map(|c| match c { b'&' => &b"&amp;"[..], b'<' => b"&lt;", b'>' => b"&gt;", _ => std::slice::from_ref(c) }).copied().collect::<Vec<u8>>(), t.enc());
            x = self.new_str(b, e);
        }
        if let Some(e) = self.io(s, WRITABLE)?.ext
            && let Some(t) = self.str(x)
            && e != Enc::BINARY
            && t.enc() != e
            && (options || !(t.is_ascii() && e.ascii_compat()))
        {
            x = self.io_encode(s, x, e, top)?;
        }
        let mut b = self.string_bytes(x).unwrap_or(&[]).to_vec();
        // (one byte order mark, at the start)
        let d = self.io(s, WRITABLE)?;
        if let Some(e) = d.ext
            && let Some(m) = match e.name() { "UTF-16" => Some(&b"\xFE\xFF"[..]), "UTF-32" => Some(&b"\0\0\xFE\xFF"[..]), _ => None }
            && b.starts_with(m)
        {
            if d.is(MARKED) {
                b.drain(..m.len());
            }
            d.set(MARKED, true);
        }
        self.io_write(s, &b, top)?;
        let more = if self.io(s, 0)?.is(CRLF) { b.iter().filter(|&&c| c == b'\n').count() } else { 0 };
        Ok(b.len() + more)
    }

    /// The usual write: the buffer takes the String `x` as it is, and (`line`: `io_write_line`) a newline.  False: it does not.
    #[inline]
    fn io_append(&mut self, s: At, x: Value, line: Option<bool>) -> bool {
        let v = self.at(s);
        let Some(d) = self.heap.external_mut::<IoData>(v) else { return false };
        if d.mode & (INITED | WRITABLE | CLOSED | SYNC | TTY | CRLF | CR | OPTIONS) != INITED | WRITABLE || d.ext.is_some() || !d.rbuf.is_empty() {
            return false;
        }
        let mut w = std::mem::take(&mut d.wbuf);
        let had = w.len();
        let b = self.string_bytes(x).unwrap_or(&[]);
        let fits = w.len() + b.len() + 1 < BUF;
        if fits {
            w.extend_from_slice(b);
            if line.is_some_and(|always| always || !b.ends_with(b"\n")) {
                w.push(b'\n');
            }
        }
        let d = self.heap.external_mut::<IoData>(v).expect("an IO");
        d.put += (w.len() - had) as u64;
        d.wbuf = w;
        fits
    }

    /// The String `x` and a newline, unless it ends with one (`always`: no matter); in one write, if the IO has no buffer.
    pub(crate) fn io_write_line(&mut self, s: At, x: Value, always: bool, top: usize) -> Result<()> {
        if !self.is_frozen(self.at(s)) && self.io_append(s, x, Some(always)) {
            return Ok(());
        }
        let b = self.string_bytes(x).unwrap_or(&[]);
        if always || !b.ends_with(b"\n") {
            let t = self.str(x).expect("a String");
            let e = t.enc();
            if e.ascii_compat() {
                let line = [t.b, b"\n"].concat();
                let l = self.new_str(line, e);
                return self.io_write_value(s, l, top).map(|_| ());
            }
            self.io_write_value(s, x, top)?;
            return self.io_write(s, b"\n", top);
        }
        self.io_write_value(s, x, top).map(|_| ())
    }

    /// The end of the program: what the IOs have not written yet, STDOUT last.
    pub(crate) fn flush_all(&mut self) {
        for std in [0, STD] {
            self.heap.each_external::<IoData>(&mut |d| if d.mode & STD == std { d.flush_now() });
        }
    }

    /// `f`, and once more after a collection if there was no descriptor left: IOs that nothing refers to have some.
    pub(crate) fn with_fds<T>(&mut self, mut f: impl FnMut(&mut Self) -> Result<std::io::Result<T>>) -> Result<std::io::Result<T>> {
        match f(self)? {
            Err(e) if matches!(e.raw_os_error(), Some(23 | 24)) => {
                self.collect(ClassId::OBJECT, &mut ());
                f(self)
            }
            r => Ok(r),
        }
    }

    /// The encoding of what is read.
    fn io_enc(&mut self, s: At) -> Enc {
        let v = self.at(s);
        match self.heap.external::<IoData>(v) {
            Some(IoData { ext: Some(e), .. }) => *e,
            _ => self.default_external(),
        }
    }

    /// The encoding of the characters that it gives.
    fn io_text_enc(&mut self, s: At) -> Enc {
        let e = self.io_enc(s);
        let v = self.at(s);
        self.heap.external::<IoData>(v).and_then(|d| d.int).filter(|_| e != Enc::BINARY).unwrap_or(e)
    }

    /// Before the bytes are used as such: none may be in the converted text.
    fn io_bytes(&mut self, s: At) -> Result<&mut IoData> {
        if self.io(s, READABLE)?.converted() > 0 {
            return io_error(self, "byte oriented read for character buffered IO");
        }
        self.io(s, READABLE)
    }

    /// More to read for the character operations, up to where `until` says: false at the end.
    ///
    /// Of converted text no more than is asked for, as CRuby: what is after it is still bytes, and the position is there.
    fn io_more(&mut self, s: At, text: bool, until: Until, top: usize) -> Result<bool> {
        if !text {
            return Ok(self.io_fill(s, BUF, "io_fillbuf", top)? > 0);
        }
        let ext = self.io_enc(s);
        let to = self.io_text_enc(s);
        let mut end = false;
        loop {
            let d = self.io(s, READABLE)?;
            let mut from = d.order.unwrap_or(ext);
            // UTF-16 and UTF-32: the byte order mark says which.
            if from.dummy() && matches!(from.name(), "UTF-16" | "UTF-32") && to != from {
                let (big, little): (&[u8], &[u8]) = if from.name() == "UTF-16" { (b"\xFE\xFF", b"\xFF\xFE") } else { (b"\0\0\xFE\xFF", b"\xFF\xFE\0\0") };
                let mark = [(big, "BE"), (little, "LE")].into_iter().find(|m| d.ahead().starts_with(m.0));
                if let Some((m, order)) = mark {
                    d.take(m.len());
                    from = Enc::find(format!("{}{order}", from.name()).as_bytes()).expect("in the table");
                    d.order = Some(from);
                } else if d.unread() < big.len() && !end {
                    end = self.io_fill(s, BUF, "io_fillbuf", top)? == 0;
                    continue;
                }
            }
            let had = d.cbuf.len();
            let marked = d.marked;
            let big = (to.dummy() && to != from).then(|| big_endian(to)).flatten();
            match d.convert(from, big.unwrap_or(to), until, end, big.is_some()) {
                _ if d.cbuf.len() > had => return Ok(true),
                One::Bad(n) => return self.io_bad_text(s, from, big.filter(|_| marked).unwrap_or(to), n, top),
                One::Cut if end => {
                    let n = self.io(s, READABLE)?.unread();
                    return self.io_bad_text(s, from, big.filter(|_| marked).unwrap_or(to), n, top);
                }
                _ if end => return Ok(false),
                _ => end = self.io_fill(s, BUF, "io_fillbuf", top)? == 0,
            }
        }
    }

    /// `x.encode(to)`, with the IO's options.
    fn io_encode(&mut self, s: At, x: Value, to: Enc, top: usize) -> Result {
        self.push_root(x);
        let to = self.new_ascii(to.name());
        let x = self.pop_root();
        if self.heap.external::<IoData>(self.at(s)).is_some_and(|d| d.is(OPTIONS)) {
            let h = self.get_ivar(self.at(s), intern("ecopts"));
            return self.send_kw(x, intern("encode"), &[to, h], crate::vm::NO_BLOCK, true, top);
        }
        self.send(x, intern("encode"), &[to], top)
    }

    /// The exception of `String#encode` for the `n` bytes that are next, which are gone then; or what its options say.
    fn io_bad_text(&mut self, s: At, from: Enc, to: Enc, n: usize, top: usize) -> Result<bool> {
        let d = self.io(s, READABLE)?;
        // (the bytes after it are in the message)
        let more = if d.is(OPTIONS) { 0 } else { 4 };
        let b = d.ahead()[..d.unread().min(n + more)].to_vec();
        d.take(n);
        let b = self.new_str(b, from);
        let b = self.io_encode(s, b, to, top)?;
        let b = self.string_bytes(b).unwrap_or(&[]).to_vec();
        let d = self.io(s, READABLE)?;
        d.cbuf.extend_from_slice(&b);
        d.marked = true;
        Ok(true)
    }

    /// At most `n` bytes, waiting for all of them (CRuby's io_fread: nothing is read ahead).
    fn io_read_n(&mut self, s: At, n: usize, top: usize) -> Result<Vec<u8>> {
        self.io_bytes(s)?;
        loop {
            let have = self.io(s, READABLE)?.unread();
            // (a length far beyond the data takes no memory before it comes)
            if have >= n || self.io_fill(s, (n - have).min(1 << 20), "io_fread", top)? == 0 {
                let d = self.io(s, READABLE)?;
                let k = n.min(d.unread());
                return Ok(d.take(k));
            }
        }
    }

    fn io_read_all(&mut self, s: At, top: usize) -> Result<Vec<u8>> {
        let d = self.io(s, READABLE)?;
        if d.converting() {
            while self.io_more(s, true, Until::All, top)? {}
            let d = self.io(s, READABLE)?;
            let n = d.converted();
            return Ok(d.take_text(true, n));
        }
        // The rest of a file at once, and one byte more to see its end.
        let left = sys::stat(d.fd).ok().filter(|m| m.is_file()).and_then(|m| m.len().checked_sub(sys::seek(d.fd, 0, 1).ok()? as u64)).unwrap_or(0) as usize;
        let mut n = left.clamp(BUF - 1, 1 << 30) + 1;
        while self.io_fill(s, n, "io_fread", top)? != 0 {
            n = BUF.max(self.io(s, READABLE)?.unread() / 2);
        }
        let d = self.io(s, READABLE)?;
        let n = d.unread();
        Ok(d.take(n))
    }

    /// One line (CRuby's rb_io_getline_0), and whether it counts: one cut by `limit` does not.
    /// `sep` None: the rest; empty: a paragraph.
    fn io_gets(&mut self, s: At, sep: Option<&[u8]>, limit: Option<usize>, chomp: bool, top: usize) -> Result<Option<(Vec<u8>, bool)>> {
        let para = sep.is_some_and(<[u8]>::is_empty);
        let text = self.io(s, READABLE)?.converting();
        let enc = self.io_text_enc(s);
        let nl = unit(enc, b'\n');
        if para {
            self.io_skip_newlines(s, text, &nl, top)?;
        }
        if sep.is_none() && limit.is_none() {
            let b = self.io_read_all(s, top)?;
            return Ok((!b.is_empty()).then_some((b, true)));
        }
        let two = if para { [&nl[..], &nl].concat() } else { Vec::new() };
        let sep: Option<&[u8]> = if para { Some(&two) } else { sep };
        let (mut seen, mut limit) = (0, limit);
        let mut extra = 16;
        let (n, found) = loop {
            let d = self.io(s, READABLE)?;
            let data = d.text(text);
            let there = data.len();
            let data = &data[..data.len().min(limit.unwrap_or(usize::MAX))];
            if let Some(p) = sep
                && let Some(i) = find_sep(data, p, seen, enc)
            {
                break (i + p.len(), true);
            }
            seen = data.len().saturating_sub(sep.map_or(0, |p| p.len() - 1));
            match limit {
                Some(l) if data.len() >= l => {
                    // Not in the middle of a character: a byte more until it is whole.
                    let h = enc.head(data, l - 1);
                    if extra > 0 && enc.precise_len(&data[h..]).is_none() && enc.bad_len(&data[h..]).1 {
                        extra -= 1;
                        limit = Some(l + 1);
                        if there > l {
                            continue;
                        }
                    } else {
                        break (l, false);
                    }
                }
                _ => {}
            }
            let until = match sep {
                Some(p) if limit.is_none() => Until::Byte(p[p.len() - 1]),
                _ => Until::Char,
            };
            if !self.io_more(s, text, until, top)? {
                let n = self.io(s, READABLE)?.text(text).len();
                break (n.min(limit.unwrap_or(n)), true);
            }
        };
        if n == 0 {
            return Ok(None);
        }
        let mut line = self.io(s, READABLE)?.take_text(text, n);
        if para {
            self.io_skip_newlines(s, text, &nl, top)?;
        }
        if chomp && let Some(p) = sep && line.ends_with(p) {
            line.truncate(line.len() - p.len());
            let cr = unit(enc, b'\r');
            if p == nl && line.ends_with(&cr) {
                line.truncate(line.len() - cr.len());
            }
        }
        Ok(Some((line, found)))
    }

    fn io_skip_newlines(&mut self, s: At, text: bool, nl: &[u8], top: usize) -> Result<()> {
        loop {
            let d = self.io(s, READABLE)?;
            let n = d.text(text).chunks(nl.len()).take_while(|c| *c == nl).count() * nl.len();
            let more = d.text(text).len() - n < nl.len();
            d.take_text(text, n);
            if !more || !self.io_more(s, text, Until::Char, top)? {
                return Ok(());
            }
        }
    }

    /// One character's bytes.
    fn io_getc(&mut self, s: At, top: usize) -> Result<Option<Vec<u8>>> {
        let text = self.io(s, READABLE)?.converting();
        let enc = self.io_text_enc(s);
        loop {
            let d = self.io(s, READABLE)?;
            let b = d.text(text);
            if !b.is_empty() {
                if let Some(n) = enc.precise_len(&b[..b.len().min(16)]) {
                    return Ok(Some(d.take_text(text, n)));
                }
                if !enc.bad_len(&b[..b.len().min(16)]).1 || b.len() >= 16 {
                    return Ok(Some(d.take_text(text, 1)));
                }
            }
            if !self.io_more(s, text, Until::Char, top)? {
                let d = self.io(s, READABLE)?;
                let n = d.text(text).len();
                return Ok((n > 0).then(|| d.take_text(text, n)));
            }
        }
    }

    pub(crate) fn io_give_back(&mut self, s: At) {
        let v = self.at(s);
        if let Some(d) = self.heap.external_mut::<IoData>(v)
            && !d.is(CLOSED)
        {
            d.give_back(true);
        }
    }

    /// Before the descriptor's position is used or moved.
    fn io_settle(&mut self, s: At, discard: bool, top: usize) -> Result<&mut IoData> {
        self.io(s, 0)?;
        self.io_flush(s, top)?;
        let d = self.io(s, 0)?;
        d.give_back(discard);
        Ok(d)
    }

    /// Closes it: the first error, and the child's end.
    pub(crate) fn io_close(&mut self, s: At, top: usize) -> Result<Option<(i32, i32)>> {
        let v = self.at(s);
        match self.heap.external::<IoData>(v) {
            Some(d) if !d.is(INITED) => return io_error(self, "uninitialized stream"),
            Some(d) if !d.is(CLOSED) => {}
            _ => return Ok(None),
        }
        // Other Threads wait in a read or a write: those end (an IOError there) before it is closed.
        let me = self.threads.current() as u32 + 1;
        let d = self.heap.external_mut::<IoData>(v).expect("an IO");
        if d.closed_by_another(me) {
            // (another closes it already)
            return Ok(None);
        }
        let first = d.closer == 0;
        let others = |d: &IoData| [d.reader, d.writer].iter().any(|&t| t != 0 && t != me);
        if others(d) {
            d.closer = me;
            let fds = [d.fd, d.wfd];
            fds.iter().filter(|&&fd| fd >= 0).for_each(|&fd| self.blop_cancel_fd(fd));
        }
        let mut left = Ok(());
        while left.is_ok() && self.heap.external::<IoData>(self.at(s)).is_some_and(others) {
            left = self.wait_on(crate::vm::thread::On::Io, self.at(s), None, top).map(|_| ());
        }
        // (a handler that raises leaves it open, with what is not written yet)
        let flushed = left.and_then(|()| self.io_flush_as(s, "fptr_finalize_flush", top));
        let v = self.at(s);
        let d = self.heap.external_mut::<IoData>(v).expect("an IO");
        if first {
            d.closer = 0;
        }
        let flushed = flushed?;
        if d.is(CLOSED) {
            return flushed.map(|()| None);
        }
        d.wbuf = Vec::new();
        d.rbuf = Vec::new();
        d.rpos = 0;
        d.set(CLOSED, true);
        let fds = [d.fd, d.wfd];
        fds.iter().filter(|&&fd| fd >= 0).for_each(|&fd| self.blop_cancel_fd(fd));
        let v = self.at(s);
        let d = self.heap.external_mut::<IoData>(v).expect("an IO");
        let closed = d.close_fds();
        let pid = std::mem::take(&mut d.pid);
        let end = if pid != 0 { self.wait_child(pid, top).inspect_err(|_| orphan(pid))? } else { None };
        flushed?;
        if let Err(e) = closed {
            return errno_error(self, crate::blop::errno_of(e) as i64, None, None);
        }
        Ok(end)
    }

    /// Waits for the end of the child `pid`: its status; None: there is no such child (any more).
    pub(crate) fn wait_child(&mut self, pid: i32, top: usize) -> Result<Option<(i32, i32)>> {
        let ask = |pid: i32| match sys::wait_child(pid, WNOHANG) {
            Ok((0, _)) => None,
            Ok(r) => Some(Some(r)),
            Err(_) => Some(None),
        };
        if let Some(r) = ask(pid) {
            return Ok(r);
        }
        let fd = sys::pid_fd(pid).ok();
        let r = self.blop_until(fd, top, |_| Ok(ask(pid)));
        fd.inspect(|&fd| _ = sys::close_fd(fd));
        r
    }
}

/// How much text is converted at once: a character, all that is there, or up to one that ends with the byte.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Until {
    Char,
    All,
    Byte(u8),
}

impl IoData {
    /// Another Thread than `me` closes it: nothing more is begun (its cancel ended only what was under way).
    fn closed_by_another(&self, me: u32) -> bool { self.closer != 0 && self.closer != me }

    /// Converts unread bytes to text: why it stopped (`Char`: `until`, or no byte is left).  `end`: no more will come.
    fn convert(&mut self, from: Enc, to: Enc, until: Until, end: bool, mark: bool) -> One {
        let universal = self.is(UNIVERSAL);
        let nl = unit(from, b'\n');
        let raw = &self.rbuf[self.rpos..];
        let mut i = 0;
        let why = loop {
            if i == raw.len() {
                break One::Char(0);
            }
            let at = self.cbuf.len();
            let mut n = if from == to {
                // (nothing is looked at but the ends of lines)
                let n = if from.ascii_compat() { 1 } else { from.precise_len(&raw[i..]).unwrap_or(1) };
                self.cbuf.extend_from_slice(&raw[i..i + n]);
                n
            } else {
                if mark && !self.marked {
                    self.cbuf.extend_from_slice(if to.min_len() == 2 { b"\xFE\xFF" } else { b"\0\0\xFE\xFF" });
                }
                match crate::encoding::convert_one(from, to, &raw[i..], &mut self.cbuf) {
                    One::Char(n) => {
                        self.marked = true;
                        n
                    }
                    why => {
                        self.cbuf.truncate(at);
                        break why;
                    }
                }
            };
            // "\r\n" and "\r" are "\n"
            if universal && self.cbuf[at..] == b"\r"[..] {
                let next = &raw[i + n..];
                if next.len() < nl.len() && !end {
                    self.cbuf.truncate(at);
                    break One::Char(0);
                }
                if next.starts_with(&nl) {
                    n += nl.len();
                }
                self.cbuf[at] = b'\n';
            }
            i += n;
            if until == Until::Char || matches!(until, Until::Byte(b) if self.cbuf.last() == Some(&b)) {
                break One::Char(0);
            }
        };
        self.rpos += i;
        if self.rpos == self.rbuf.len() {
            self.rbuf.clear();
            self.rpos = 0;
        }
        why
    }
}

/// What UTF-16 and UTF-32 are written in, after a byte order mark.
fn big_endian(e: Enc) -> Option<Enc> {
    match e.name() {
        "UTF-16" => Enc::find(b"UTF-16BE"),
        "UTF-32" => Enc::find(b"UTF-32BE"),
        _ => None,
    }
}

/// `c` (ASCII) in `e`.
fn unit(e: Enc, c: u8) -> Vec<u8> {
    let mut b = vec![0; if e.ascii_compat() { 1 } else { e.min_len().max(1) }];
    let at = if matches!(e.kind(), crate::enc::Kind::Utf16(false) | crate::enc::Kind::Utf32(false)) { 0 } else { b.len() - 1 };
    b[at] = c;
    b
}

/// The first `sep` in `b` from `from` on, where a character starts.
fn find_sep(b: &[u8], sep: &[u8], from: usize, enc: Enc) -> Option<usize> {
    let mut from = from;
    loop {
        let i = from + if sep.len() == 1 { b[from.min(b.len())..].iter().position(|&c| c == sep[0])? } else { b[from.min(b.len())..].windows(sep.len()).position(|w| w == sep)? };
        // (UTF-8's characters have no other's first byte in them)
        if enc == Enc::UTF8 && !matches!(sep[0], 0x80..=0xBF) || enc.single() || enc.head(b, i) == i {
            return Some(i);
        }
        from = i + 1;
    }
}

/// The three standard streams, STDIN, STDOUT, STDERR (`Vm::std_streams`: roots).
pub(crate) fn make_std_streams(vm: &mut Vm, io: ClassId) {
    for (fd, name, mode) in [(0, "<STDIN>", READABLE), (1, "<STDOUT>", WRITABLE), (2, "<STDERR>", WRITABLE | SYNC)] {
        let d = IoData::on(fd, mode | AUTOCLOSE | STD, Some(name.as_bytes().to_vec()));
        let v = vm.new_external(io, d);
        vm.std_streams[fd as usize] = v;
    }
}

// ---- the primitives of io.rb -------------------------------------------------------------

fn fix(n: i64) -> Value { Value::fixnum(n).unwrap() }

fn int(vm: &Vm, a: &Args, i: usize) -> Result<i64> {
    let v = vm.arg(a, i);
    if v.is_fixnum() { Ok(v.as_fixnum()) } else { err(ClassId::RANGE_ERROR, "bignum too big to convert into 'long'") }
}

fn str_or_nil(vm: &mut Vm, b: Option<Vec<u8>>) -> Value { b.map_or(Value::NIL, |b| vm.new_external_string(b)) }

fn enc_arg(v: Value) -> Option<Enc> { if v.is_fixnum() { Enc::at(v.as_fixnum() as usize) } else { None } }

/// The bytes of a path: a NUL is an ArgumentError.
pub(crate) fn path_arg(vm: &Vm, a: &Args, i: usize) -> Result<std::ffi::CString> { c_string(vm.bytes_arg(a, i)?) }

pub(crate) fn c_string(b: Vec<u8>) -> Result<std::ffi::CString> {
    std::ffi::CString::new(b).or_else(|_| err(ClassId::ARGUMENT_ERROR, "path name contains null byte"))
}

fn put(vm: &mut Vm, io: Value, d: IoData) -> Result<()> {
    match vm.heap.external_mut::<IoData>(io) {
        Some(slot) => *slot = d,
        None => return err(ClassId::TYPE_ERROR, "wrong argument type (expected IO)"),
    }
    Ok(())
}

/// The mode of `open(2)`'s flags.
fn mode_of(flags: i32) -> u32 { [READABLE, WRITABLE, READABLE | WRITABLE, 0][(flags & 3) as usize] | if flags & sys::O_APPEND != 0 { APPEND } else { 0 } }

/// Opens `path`: the descriptor.  Only a FIFO can wait.
pub(crate) fn open_path(vm: &mut Vm, path: &std::ffi::CStr, flags: i32, perm: u32, top: usize) -> Result<std::io::Result<i32>> {
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::FileTypeExt;
    let fifo = flags & sys::O_NONBLOCK == 0 && std::fs::metadata(std::ffi::OsStr::from_bytes(path.to_bytes())).is_ok_and(|m| m.file_type().is_fifo());
    vm.with_fds(|vm| {
        if !fifo || flags & 3 == 2 {
            loop {
                match sys::open_path(path, flags, perm) {
                    Err(e) if e.raw_os_error() == Some(sys::EINTR) => vm.check_ints_blocking(top)?,
                    r => return Ok(r),
                }
            }
        }
        let p = path.to_owned();
        let w = match crate::blop::Worker::new(move || sys::open_path(&p, flags, perm).map(|fd| fd as usize), |fd| _ = sys::close_fd(fd as i32)) {
            Ok(w) => w,
            Err(e) => return Ok(Err(e)),
        };
        Ok(vm.blop_wait(Op::Cfunc(w), None, top)?.1.map(|fd| fd as i32).map_err(std::io::Error::from_raw_os_error))
    })
}

fn open_error<T>(vm: &mut Vm, e: std::io::Error, path: &[u8]) -> Result<T> { errno_error(vm, crate::blop::errno_of(e) as i64, Some("rb_sysopen"), Some(path)) }

pub fn define_helpers(vm: &mut Vm) {
    let k = ClassId::KERNEL;
    // The conversions of arguments, as CRuby's StringValue and NUM2LONG do them (of a BasicObject too).
    vm.def_private(k, "__io_str", 1, |vm, a| crate::builtins::implicit(vm, &a, 0, "to_str", "String"));
    vm.def_private(k, "__io_int", 1, |vm, a| crate::builtins::implicit(vm, &a, 0, "to_int", "Integer"));
    // __io_ask(x, name): `x.name`, false if it has no such method.
    vm.def_private(k, "__io_ask", 2, |vm, a| {
        let name = vm.name_arg(&a, 1)?.name().to_string();
        Ok(crate::builtins::check_funcall_arg(vm, &a, 0, &name, |_| [])?.unwrap_or(Value::FALSE))
    });
    vm.def_private(k, "__io_has", 2, |vm, a| {
        let c = vm.class_of(vm.arg(&a, 0));
        let ask = intern("respond_to?");
        if vm.lookup(c, ask).is_none() {
            let name = vm.name_arg(&a, 1)?;
            return Ok(Value::bool(vm.lookup(c, name).is_some()));
        }
        let r = vm.send(vm.arg(&a, 0), ask, &[vm.arg(&a, 1), Value::TRUE], a.top())?;
        Ok(Value::bool(r.truthy()))
    });
    vm.def_private(k, "__io_class_of", 1, |vm, a| {
        let n = crate::builtins::operand_name(vm, vm.arg(&a, 0));
        Ok(vm.new_ascii(n))
    });
    // __io_open(io, path, flags, perm): the file `path`, opened as open(2) does with the flags.
    vm.def_private(k, "__io_open", 4, |vm, a| {
        let path = path_arg(vm, &a, 1)?;
        let (flags, perm) = (int(vm, &a, 2)? as i32, int(vm, &a, 3)? as u32);
        match open_path(vm, &path, flags, perm, a.top())? {
            Ok(fd) => {
                let d = IoData::on(fd, mode_of(flags) | AUTOCLOSE, Some(path.into_bytes()));
                put(vm, vm.arg(&a, 0), d).map(|()| Value::NIL)
            }
            Err(e) => open_error(vm, e, path.to_bytes()),
        }
    });
    // __fd_open(path, flags, perm): a number (IO.sysopen, redirections).
    vm.def_private(k, "__setsid", 0, |vm, _| match crate::signal_os::setsid() {
        Ok(pid) => Ok(fix(pid)),
        Err(e) => errno_error(vm, e as i64, None, None),
    });
    vm.def_private(k, "__fd_open", 3, |vm, a| {
        let path = path_arg(vm, &a, 0)?;
        let (flags, perm) = (int(vm, &a, 1)? as i32, int(vm, &a, 2)? as u32);
        match open_path(vm, &path, flags, perm, a.top())? {
            Ok(fd) => Ok(fix(fd as i64)),
            Err(e) => open_error(vm, e, path.to_bytes()),
        }
    });
    vm.def_private(k, "__fd_close", 1, |vm, a| {
        let _ = sys::close_fd(int(vm, &a, 0)? as i32);
        Ok(Value::NIL)
    });
    // __fd_pipe: [read end, write end], which block.
    vm.def_private(k, "__fd_pipe", 0, |vm, _| match vm.with_fds(|_| Ok(sys::pipe()))? {
        Ok((r, w)) => Ok(vm.new_array(vec![fix(r as i64), fix(w as i64)])),
        Err(e) => errno_error(vm, crate::blop::errno_of(e) as i64, None, None),
    });
    // __io_fdopen(io, fd, flags or nil, autoclose, path): an IO on a descriptor the program has.
    vm.def_private(k, "__io_fdopen", 5, |vm, a| {
        let fd = i32::try_from(int(vm, &a, 1)?).unwrap_or(-1);
        let is = match sys::status_flags(fd) {
            Ok(f) => f,
            Err(e) => return errno_error(vm, crate::blop::errno_of(e) as i64, None, None),
        };
        let flags = if vm.arg(&a, 2) == Value::NIL { is } else { int(vm, &a, 2)? as i32 };
        // (CRuby's rb_io_oflags: the descriptor can do what is asked)
        if is & 3 != 2 && is & 3 != flags & 3 {
            return errno_error(vm, sys::EINVAL as i64, None, None);
        }
        let path = vm.string_bytes(vm.arg(&a, 4)).map(<[u8]>::to_vec);
        let auto = if vm.arg(&a, 3).truthy() { AUTOCLOSE } else { 0 };
        let d = IoData::on(fd, mode_of(flags) | auto, path);
        put(vm, vm.arg(&a, 0), d).map(|()| Value::NIL)
    });
    // __io_pipe_end(io, fd, write): one end of a pipe or of a popen, not blocking.
    vm.def_private(k, "__io_pipe_end", 3, |vm, a| {
        let (fd, w) = (int(vm, &a, 1)? as i32, vm.arg(&a, 2).truthy());
        let _ = sys::set_nonblock(fd, true);
        put(vm, vm.arg(&a, 0), IoData::on(fd, AUTOCLOSE | if w { WRITABLE | SYNC } else { READABLE }, None)).map(|()| Value::NIL)
    });
    // __io_child(io, write end or nil, pid): what a popen adds.
    vm.def_private(k, "__io_child", 3, |vm, a| {
        let pid = int(vm, &a, 2)? as i32;
        let wfd = if vm.arg(&a, 1) == Value::NIL { None } else { Some(int(vm, &a, 1)? as i32) };
        let d = open_io(vm, vm.arg(&a, 0), 0)?;
        d.pid = pid;
        d.set(SYNC, true);
        if let Some(w) = wfd {
            let _ = sys::set_nonblock(w, true);
            d.wfd = w;
            d.set(WRITABLE, true);
        }
        Ok(Value::NIL)
    });
    // __io_blocking(io): for a child that gets the descriptor (O_NONBLOCK is of the open file, which both have).
    vm.def_private(k, "__io_blocking", 1, |vm, a| {
        let d = open_io(vm, vm.arg(&a, 0), 0)?;
        for fd in [d.fd, d.wfd] {
            if fd >= 0 {
                let _ = sys::set_nonblock(fd, false);
            }
        }
        d.look();
        Ok(Value::NIL)
    });
    vm.def_private(k, "__io_flags", 1, |vm, a| Ok(fix(vm.heap.external::<IoData>(vm.arg(&a, 0)).map_or(0, |d| d.mode as i64))));
    vm.def_private(k, "__io_setflag", 3, |vm, a| {
        let bit = int(vm, &a, 1)? as u32;
        let on = vm.arg(&a, 2).truthy();
        open_io(vm, vm.arg(&a, 0), 0)?.set(bit & (SYNC | BINMODE | AUTOCLOSE | UNIVERSAL | CRLF | CR | XML), on);
        Ok(Value::NIL)
    });
    vm.def_private(k, "__io_set_options", 2, |vm, a| {
        open_io(vm, vm.arg(&a, 0), 0)?.set(OPTIONS, true);
        vm.set_ivar_unchecked(vm.arg(&a, 0), intern("ecopts"), vm.arg(&a, 1))?;
        Ok(Value::NIL)
    });
    vm.def_private(k, "__io_fd", 1, |vm, a| Ok(fix(open_io(vm, vm.arg(&a, 0), 0)?.fd as i64)));
    vm.def_private(k, "__io_cloexec", 2, |vm, a| {
        let to = vm.arg(&a, 1);
        let d = open_io(vm, vm.arg(&a, 0), 0)?;
        let (fd, wfd) = (d.fd, d.wfd);
        let r = if to == Value::NIL { sys::cloexec(fd) } else { sys::set_cloexec(fd, to.truthy()).and_then(|()| if wfd >= 0 { sys::set_cloexec(wfd, to.truthy()) } else { Ok(()) }).map(|()| to.truthy()) };
        match r {
            Ok(b) => Ok(Value::bool(b)),
            Err(e) => errno_error(vm, crate::blop::errno_of(e) as i64, None, None),
        }
    });
    // __io_wait(io, events, seconds or nil): the events that are there (perhaps not those asked for), nil when the time is
    // over, true if what was read ahead is enough.
    vm.def_private(k, "__io_wait", 3, |vm, a| {
        let events = int(vm, &a, 1)? as i16;
        let time = seconds(vm, vm.arg(&a, 2))?;
        let d = open_io(vm, vm.arg(&a, 0), 0)?;
        let time = time.or(d.timeout);
        if events & 1 != 0 && d.waiting() > 0 {
            return Ok(Value::TRUE);
        }
        let fd = if events == 4 { d.wfd() } else { d.fd };
        let (op, r) = vm.blop_wait(Op::poll1(fd, events), time.map(|t| Instant::now() + t), a.top())?;
        let Op::Poll(f) = op else { unreachable!("the operation given") };
        match r {
            Ok(0) => Ok(Value::NIL),
            // (a hang up is readable, an error writable too, whatever was asked for)
            Ok(_) => match f[0].revents() {
                r if r & 32 != 0 => errno_error(vm, sys::EBADF as i64, None, None),
                r => Ok(fix((r & 7 | if r & 24 != 0 { 1 } else { 0 } | if r & 8 != 0 { 4 } else { 0 }) as i64)),
            },
            Err(sys::EBADF) => io_error(vm, "stream closed in another thread"),
            Err(e) => errno_error(vm, e as i64, None, None),
        }
    });
    // __io_select([io, events, ..], seconds or nil): the events of each, or nil.  Unread data is readable.
    vm.def_private(k, "__io_select", 2, |vm, a| {
        let time = seconds(vm, vm.arg(&a, 1))?;
        let n = vm.array(vm.arg(&a, 0)).map_or(0, |x| x.len());
        let (mut fds, mut there) = (Vec::new(), Vec::new());
        for i in (0..n).step_by(2) {
            let x = vm.array(vm.arg(&a, 0)).expect("an Array");
            let (io, ev) = (x[i], x[i + 1].as_fixnum() as i16);
            let d = open_io(vm, io, 0)?;
            there.push(if ev == 1 && d.waiting() > 0 { 1i64 } else { 0 });
            fds.push(crate::signal_os::PollFd::new(if ev == 4 { d.wfd() } else { d.fd }, ev));
        }
        let now = there.iter().any(|&t| t != 0);
        let deadline = if now { Some(Instant::now()) } else { time.map(|t| Instant::now() + t) };
        let (op, r) = vm.blop_wait(Op::Poll(fds), deadline, a.top())?;
        let Op::Poll(fds) = op else { unreachable!("the operation given") };
        match r {
            Ok(0) if !now => return Ok(Value::NIL),
            Ok(_) => {}
            Err(sys::EBADF) => return io_error(vm, "stream closed in another thread"),
            Err(e) => return errno_error(vm, e as i64, Some("select(2)"), None),
        }
        if fds.iter().any(|f| f.revents() & 32 != 0) {
            return errno_error(vm, sys::EBADF as i64, None, None);
        }
        let r = fds.iter().zip(&there).map(|(f, &t)| fix(t | (f.revents() != 0) as i64)).collect();
        Ok(vm.new_array(r))
    });
    vm.def_private(k, "__io_path", 1, |vm, a| {
        let Some(d) = vm.heap.external::<IoData>(vm.arg(&a, 0)) else { return Ok(Value::NIL) };
        let p = d.path.clone();
        Ok(str_or_nil(vm, p))
    });
    // The encodings, by their numbers: [external, internal].
    vm.def_private(k, "__io_encs", 1, |vm, a| {
        let d = open_io(vm, vm.arg(&a, 0), 0)?;
        let n = |e: Option<Enc>| e.map_or(Value::NIL, |e| fix(e.index() as i64));
        let r = vec![n(d.ext), n(d.int)];
        Ok(vm.new_array(r))
    });
    vm.def_private(k, "__io_set_encs", 3, |vm, a| {
        let (e, i) = (enc_arg(vm.arg(&a, 1)), enc_arg(vm.arg(&a, 2)));
        let d = open_io(vm, vm.arg(&a, 0), 0)?;
        d.drop_text();
        d.set(MARKED, false);
        (d.ext, d.int) = (e, i.filter(|i| Some(*i) != e));
        Ok(Value::NIL)
    });
    vm.def_private(k, "__io_timeout", 1, |vm, a| {
        let t = open_io(vm, vm.arg(&a, 0), 0)?.timeout;
        Ok(t.map_or(Value::NIL, |t| vm.new_float(t.as_secs_f64())))
    });
    vm.def_private(k, "__io_set_timeout", 2, |vm, a| {
        let t = seconds(vm, vm.arg(&a, 1))?;
        open_io(vm, vm.arg(&a, 0), 0)?.timeout = t;
        Ok(Value::NIL)
    });
    vm.def_private(k, "__io_lineno", 1, |vm, a| Ok(fix(vm.io_reads(a.at(0), a.top())?.lineno)));
    vm.def_private(k, "__io_set_lineno", 2, |vm, a| {
        let n = int(vm, &a, 1)?;
        open_io(vm, vm.arg(&a, 0), READABLE)?.lineno = n;
        Ok(Value::NIL)
    });
    // __io_read(io, n): n bytes (nil at the end), or (n nil) the rest.
    vm.def_private(k, "__io_read", 2, |vm, a| {
        let s = a.at(0);
        if vm.arg(&a, 1) == Value::NIL {
            let b = vm.io_read_all(s, a.top())?;
            let e = vm.io_text_enc(s);
            return Ok(vm.new_str(b, e));
        }
        let n = int(vm, &a, 1)? as usize;
        let b = vm.io_read_n(s, n, a.top())?;
        Ok(if b.is_empty() && n > 0 { Value::NIL } else { vm.new_str(b, Enc::BINARY) })
    });
    // __io_read_some(io, n, how): what is there, after a wait for the first byte (0, `readpartial`), without one (1,
    // `read_nonblock`: false if nothing is there), or not from the buffer (2, `sysread`); nil at the end.
    vm.def_private(k, "__io_read_some", 3, |vm, a| {
        let (n, how) = (int(vm, &a, 1)? as usize, int(vm, &a, 2)?);
        let s = a.at(0);
        let d = vm.io_bytes(s)?;
        if how == 2 && d.unread() > 0 {
            return io_error(vm, "sysread for buffered IO");
        }
        if n > 0 && d.unread() == 0 {
            if how == 1 {
                let (fd, ask) = (d.fd, d.is(ASK));
                let _ = (sys::set_nonblock(fd, true), ask);
                let d = vm.io(s, READABLE)?;
                d.look();
                if crate::signal_os::poll(&mut [crate::signal_os::PollFd::new(fd, 1)], Some(Duration::ZERO), true) == 0 {
                    return Ok(Value::FALSE);
                }
            }
            if vm.io_fill(s, n, ["io_getpartial", "read_nonblock", "rb_io_sysread"][how as usize], a.top())? == 0 {
                return Ok(Value::NIL);
            }
        }
        let d = vm.io(s, READABLE)?;
        let k = n.min(d.unread());
        let b = d.take(k);
        Ok(vm.new_str(b, Enc::BINARY))
    });
    // __io_write_some(io, string, wait): past the buffer, by one write(2).  `syswrite` waits, and does not write
    // out what the buffer has; the other does, and gives false if it would wait.
    vm.def_private(k, "__io_write_some", 3, |vm, a| {
        let s = a.at(0);
        let b = vm.bytes_arg(&a, 1)?;
        vm.io_writes(s)?;
        if vm.arg(&a, 2).truthy() {
            // (a blocking descriptor's write(2) takes all, though we give it pieces)
            let once = !vm.io(s, WRITABLE)?.is(ASK);
            return Ok(fix(vm.io_write_through(s, b, once, "rb_io_syswrite", a.top())? as i64));
        }
        vm.io_flush(s, a.top())?;
        let d = vm.io(s, WRITABLE)?;
        let fd = d.wfd();
        let _ = sys::set_nonblock(fd, true);
        d.look();
        match sys::write(fd, &b).map_err(crate::blop::errno_of) {
            Ok(n) => Ok(fix(n as i64)),
            Err(sys::EAGAIN) => Ok(Value::FALSE),
            Err(e) => call_error(vm, s, e, "write would block"),
        }
    });
    // __io_gets(io, sep, limit, chomp): sep is a String or nil (the rest); limit an Integer or nil.  Sets `$.`.
    vm.def_private(k, "__io_gets", 4, |vm, a| {
        let mut sep = vm.string_bytes(vm.arg(&a, 1)).map(<[u8]>::to_vec);
        // (CRuby's check_getline_args)
        if let Some(t) = vm.str(vm.arg(&a, 1)).filter(|t| !t.b.is_empty()) {
            let (of, ascii) = (t.enc(), t.is_ascii());
            let e = vm.io_text_enc(a.at(0));
            if e != of && (!ascii || !e.ascii_compat()) {
                if vm.arg(&a, 1) != vm.global(intern("$/")) || sep.as_deref() != Some(b"\n") {
                    return err(ClassId::ARGUMENT_ERROR, format!("encoding mismatch: {} IO with {} RS", e.name(), of.name()));
                }
                sep = Some(unit(e, b'\n'));
            }
        }
        let limit = if vm.arg(&a, 2) == Value::NIL { None } else { Some(int(vm, &a, 2)? as usize) };
        let chomp = vm.arg(&a, 3).truthy();
        let s = a.at(0);
        match vm.io_gets(s, sep.as_deref(), limit, chomp, a.top())? {
            Some((b, counts)) => {
                let d = vm.io(s, 0)?;
                if counts {
                    d.lineno += 1;
                    let n = d.lineno;
                    vm.set_global(intern("$."), fix(n));
                }
                let e = vm.io_text_enc(s);
                Ok(vm.new_str(b, e))
            }
            None => Ok(Value::NIL),
        }
    });
    vm.def_private(k, "__io_getbyte", 1, |vm, a| {
        if vm.io_bytes(a.at(0))?.unread() == 0 && vm.io_fill(a.at(0), BUF, "io_fillbuf", a.top())? == 0 {
            return Ok(Value::NIL);
        }
        Ok(fix(vm.io(a.at(0), READABLE)?.take(1)[0] as i64))
    });
    vm.def_private(k, "__io_getc", 1, |vm, a| match vm.io_getc(a.at(0), a.top())? {
        Some(b) => {
            let e = vm.io_text_enc(a.at(0));
            Ok(vm.new_str(b, e))
        }
        None => Ok(Value::NIL),
    });
    // __io_unget(io, string, characters): `ungetc`, or `ungetbyte`.
    vm.def_private(k, "__io_unget", 3, |vm, a| {
        let b = vm.bytes_arg(&a, 1)?;
        let chars = vm.arg(&a, 2).truthy();
        let d = if chars { vm.io_reads(a.at(0), a.top())? } else { vm.io_bytes(a.at(0))? };
        if chars && d.converting() {
            d.cbuf.splice(..d.cpos, b);
            d.cpos = 0;
        } else {
            d.unget(&b);
        }
        Ok(Value::NIL)
    });
    vm.def_private(k, "__io_eof", 1, |vm, a| Ok(Value::bool(vm.io(a.at(0), READABLE)?.waiting() == 0 && vm.io_fill(a.at(0), BUF, "io_fillbuf", a.top())? == 0)));
    // __io_seek(io, offset, whence, how): 1: `sysseek`, past the buffers; the new position.
    vm.def_private(k, "__io_seek", 4, |vm, a| {
        let (off, whence, sys_only) = (int(vm, &a, 1)?, int(vm, &a, 2)? as i32, vm.arg(&a, 3).truthy());
        let d = open_io(vm, vm.arg(&a, 0), 0)?;
        let d = if sys_only {
            if d.unread() > 0 {
                return io_error(vm, "sysseek for buffered IO");
            }
            d
        } else {
            vm.io_settle(a.at(0), true, a.top())?
        };
        match sys::seek(d.fd, off, whence) {
            Ok(p) => {
                d.drop_ahead();
                Ok(fix(p))
            }
            Err(e) => {
                let e = crate::blop::errno_of(e);
                call_error(vm, a.at(0), e, "io_setpos")
            }
        }
    });
    vm.def_private(k, "__io_tell", 1, |vm, a| {
        let d = vm.io_settle(a.at(0), false, a.top())?;
        match sys::seek(d.fd, 0, 1) {
            Ok(p) => Ok(fix(p - d.unread() as i64)),
            Err(e) => {
                let e = crate::blop::errno_of(e);
                call_error(vm, a.at(0), e, "rb_io_tell")
            }
        }
    });
    vm.def_private(k, "__io_pread", 3, |vm, a| {
        let (n, at) = (int(vm, &a, 1)? as usize, int(vm, &a, 2)?);
        vm.io_reads(a.at(0), a.top())?;
        let d = vm.io_bytes(a.at(0))?;
        let mut b = Vec::new();
        if b.try_reserve_exact(n).is_err() {
            return no_memory(vm);
        }
        b.resize(n, 0);
        let r = if at < 0 { Err(std::io::Error::from_raw_os_error(sys::EINVAL)) } else { sys::pread(d.fd, &mut b, at as u64) };
        match r {
            Ok(0) if n > 0 => Ok(Value::NIL),
            Ok(k) => {
                b.truncate(k);
                Ok(vm.new_str(b, Enc::BINARY))
            }
            Err(e) => {
                let e = crate::blop::errno_of(e);
                call_error(vm, a.at(0), e, "rb_io_pread")
            }
        }
    });
    vm.def_private(k, "__io_pwrite", 3, |vm, a| {
        let (b, at) = (vm.bytes_arg(&a, 1)?, int(vm, &a, 2)?);
        let d = vm.io_writes(a.at(0))?;
        let r = if at < 0 { Err(std::io::Error::from_raw_os_error(sys::EINVAL)) } else { sys::pwrite(d.wfd(), &b, at as u64) };
        match r {
            Ok(k) => Ok(fix(k as i64)),
            Err(e) => {
                let e = crate::blop::errno_of(e);
                call_error(vm, a.at(0), e, "rb_io_pwrite")
            }
        }
    });
    // __io_close(io): nil, or [pid, raw wait status] of a popen's child.
    vm.def_private(k, "__io_close", 1, |vm, a| {
        let had = vm.heap.external::<IoData>(vm.arg(&a, 0)).is_some_and(|d| d.pid != 0);
        Ok(match vm.io_close(a.at(0), a.top())? {
            Some((pid, st)) => vm.new_array(vec![fix(pid as i64), fix(st as i64)]),
            None => Value::bool(had),
        })
    });
    // __io_close_half(io, write): one direction of a popen in both.  False: it has not two (any more).
    vm.def_private(k, "__io_close_half", 2, |vm, a| {
        let write = vm.arg(&a, 1).truthy();
        let d = open_io(vm, vm.arg(&a, 0), 0)?;
        if d.wfd < 0 {
            use std::os::unix::fs::FileTypeExt;
            let (fd, both) = (d.fd, d.mode & (READABLE | WRITABLE) == READABLE | WRITABLE);
            if !both || !sys::stat(fd).is_ok_and(|m| m.file_type().is_socket()) {
                return Ok(Value::FALSE);
            }
            // One descriptor for both directions: the other side waits for the end of this one, which only shutdown(2) tells it.
            if write {
                vm.io_flush(a.at(0), a.top())?;
            }
            if let Err(e) = sys::end_direction(fd, write) {
                return errno_error(vm, crate::blop::errno_of(e) as i64, None, None);
            }
            let d = open_io(vm, vm.arg(&a, 0), 0)?;
            d.set(if write { WRITABLE } else { READABLE }, false);
            return Ok(Value::TRUE);
        }
        let flushed = if write { vm.io_flush(a.at(0), a.top()) } else { Ok(()) };
        let d = open_io(vm, vm.arg(&a, 0), 0)?;
        let w = std::mem::replace(&mut d.wfd, -1);
        // (to read: the write end is the only one from now on)
        let gone = if write { w } else { std::mem::replace(&mut d.fd, w) };
        d.set(if write { WRITABLE } else { READABLE }, false);
        if write {
            d.wbuf = Vec::new();
        } else {
            d.drop_ahead();
        }
        let _ = sys::close_fd(gone);
        flushed.map(|()| Value::TRUE)
    });
    vm.def_private(k, "__io_fsync", 2, |vm, a| {
        let data_only = vm.arg(&a, 1).truthy();
        open_io(vm, vm.arg(&a, 0), 0)?;
        vm.io_flush(a.at(0), a.top())?;
        let d = open_io(vm, vm.arg(&a, 0), 0)?;
        match sys::sync(d.wfd(), data_only) {
            Ok(()) => Ok(fix(0)),
            Err(e) => {
                let e = crate::blop::errno_of(e);
                call_error(vm, a.at(0), e, if data_only { "rb_io_fdatasync" } else { "rb_io_fsync" })
            }
        }
    });
    // __io_flock(io, op): 0, or false (LOCK_NB and another has it).
    vm.def_private(k, "__io_flock", 2, |vm, a| {
        let op = int(vm, &a, 1)? as i32;
        if open_io(vm, vm.arg(&a, 0), 0)?.is(WRITABLE) {
            vm.io_flush(a.at(0), a.top())?;
        }
        let s = a.at(0);
        // Never waits in the call: a lock that comes after the wait was given up would stay.
        vm.blop_retry(a.top(), |vm| {
            let fd = vm.io(s, 0)?.fd;
            match sys::lock(fd, op | 4).map_err(crate::blop::errno_of) {
                Ok(()) => Ok(Some(fix(0))),
                Err(sys::EAGAIN) if op & 4 != 0 => Ok(Some(Value::FALSE)),
                Err(sys::EAGAIN) => Ok(None),
                Err(e) => call_error(vm, s, e, "rb_file_flock"),
            }
        })
    });
    vm.def_private(k, "__io_truncate", 2, |vm, a| {
        let n = int(vm, &a, 1)?;
        open_io(vm, vm.arg(&a, 0), WRITABLE)?;
        let d = vm.io_settle(a.at(0), true, a.top())?;
        let r = if n < 0 { Err(std::io::Error::from_raw_os_error(sys::EINVAL)) } else { sys::truncate(d.fd, n as u64) };
        match r {
            Ok(()) => Ok(fix(0)),
            Err(e) => {
                let e = crate::blop::errno_of(e);
                call_error(vm, a.at(0), e, "rb_file_truncate")
            }
        }
    });
    vm.def_private(k, "__io_chmod", 2, |vm, a| {
        let m = int(vm, &a, 1)? as u32;
        match sys::chmod(open_io(vm, vm.arg(&a, 0), 0)?.fd, m) {
            Ok(()) => Ok(fix(0)),
            Err(e) => {
                let e = crate::blop::errno_of(e);
                call_error(vm, a.at(0), e, "rb_file_chmod")
            }
        }
    });
    vm.def_private(k, "__io_chown", 3, |vm, a| {
        let (u, g) = (id_arg(vm.arg(&a, 1)), id_arg(vm.arg(&a, 2)));
        match sys::chown(open_io(vm, vm.arg(&a, 0), 0)?.fd, u, g) {
            Ok(()) => Ok(fix(0)),
            Err(e) => {
                let e = crate::blop::errno_of(e);
                call_error(vm, a.at(0), e, "rb_file_chown")
            }
        }
    });
    // __io_stat(io): as __file_stat's Array.
    vm.def_private(k, "__io_stat", 1, |vm, a| match sys::stat(open_io(vm, vm.arg(&a, 0), 0)?.fd) {
        Ok(m) => crate::builtins::stat_array(vm, &m),
        Err(e) => {
            let e = crate::blop::errno_of(e);
            call_error(vm, a.at(0), e, "rb_io_stat")
        }
    });
    vm.def_private(k, "__io_isatty", 1, |vm, a| Ok(Value::bool(sys::is_tty(open_io(vm, vm.arg(&a, 0), 0)?.fd))));
    vm.def_private(k, "__io_pid", 1, |vm, a| {
        let p = open_io(vm, vm.arg(&a, 0), 0)?.pid;
        Ok(if p == 0 { Value::NIL } else { fix(p as i64) })
    });
    // __io_fcntl(io, cmd, arg): with a number.
    vm.def_private(k, "__io_fcntl", 3, |vm, a| {
        let (cmd, arg) = (int(vm, &a, 1)? as i32, int(vm, &a, 2)?);
        let d = open_io(vm, vm.arg(&a, 0), 0)?;
        let r = sys::user_fcntl(d.fd, cmd, arg);
        d.look();
        match r {
            Some(Ok(n)) => Ok(fix(n as i64)),
            Some(Err(e)) => errno_error(vm, crate::blop::errno_of(e) as i64, None, None),
            None => err(ClassId::NOT_IMPLEMENTED_ERROR, format!("fcntl({cmd}) is not implemented")),
        }
    });
    // __io_ioctl(io, request, argument): [the result, the buffer after it].
    vm.def_private(k, "__io_ioctl", 3, |vm, a| {
        let req = int(vm, &a, 1)? as u64;
        let mut buf = vm.string_bytes(vm.arg(&a, 2)).map(<[u8]>::to_vec);
        let n = if buf.is_none() { int(vm, &a, 2)? } else { 0 };
        let len = buf.as_ref().map_or(0, |b| b.len());
        let fd = open_io(vm, vm.arg(&a, 0), 0)?.fd;
        let r = match &mut buf {
            Some(b) => {
                b.resize(len + 256, 0);
                sys::user_ioctl(fd, req, b)
            }
            None => sys::user_ioctl_num(fd, req, n),
        };
        match r {
            Ok(r) => {
                let s = buf.map_or(Value::NIL, |b| vm.new_str(b[..len].to_vec(), Enc::BINARY));
                Ok(vm.new_array(vec![fix(r as i64), s]))
            }
            Err(e) => errno_error(vm, crate::blop::errno_of(e) as i64, None, None),
        }
    });
    // __io_copy(to, from): `to` (not initialized) is an IO on a new descriptor of `from`'s file (`dup`, `clone`).
    vm.def_private(k, "__io_copy", 2, |vm, a| {
        let d = vm.io_settle(a.at(1), false, a.top())?;
        let (fd, wfd) = (d.fd, d.wfd);
        let fds = vm.with_fds(|_| Ok(sys::dup_fd(fd).and_then(|n| if wfd < 0 { Ok((n, -1)) } else { sys::dup_fd(wfd).map(|w| (n, w)).inspect_err(|_| _ = sys::close_fd(n)) })))?;
        let (n, w) = match fds {
            Ok(x) => x,
            Err(e) => return errno_error(vm, crate::blop::errno_of(e) as i64, None, None),
        };
        let d = open_io(vm, vm.arg(&a, 1), 0)?;
        let mut c = like(d);
        (c.fd, c.wfd, c.mode) = (n, w, d.mode & !STD | AUTOCLOSE | COPY);
        put(vm, vm.arg(&a, 0), c).map(|()| Value::NIL)
    });
    // __io_reopen_io(io, other): the descriptor of `io` is on `other`'s file from now on.
    vm.def_private(k, "__io_reopen_io", 2, |vm, a| {
        // (what was read ahead goes back: the position is the program's, and `io` has it from now on too)
        vm.io_settle(a.at(1), false, a.top())?;
        open_io(vm, vm.arg(&a, 0), 0)?;
        vm.io_flush(a.at(0), a.top())?;
        let o = open_io(vm, vm.arg(&a, 1), 0)?;
        let pos = sys::seek(o.fd, 0, 1).map(|p| p - o.unread() as i64);
        let (from, wfrom) = (o.fd, o.wfd);
        let mut n = like(o);
        (n.mode, n.pid) = (o.mode & !(STD | AUTOCLOSE), 0);
        let d = vm.heap.external_mut::<IoData>(vm.arg(&a, 0)).expect("an IO");
        let keep = d.mode & (STD | AUTOCLOSE);
        let std = (0..=2).contains(&d.fd);
        let to = if d.fd < 0 { sys::dup_fd(from) } else if d.fd == from { Ok(d.fd) } else { sys::dup_to(from, d.fd, !std).map(|()| d.fd) };
        let to = match to {
            Ok(fd) => fd,
            Err(e) => return errno_error(vm, crate::blop::errno_of(e) as i64, None, None),
        };
        let wto = if wfrom >= 0 { sys::dup_fd(wfrom).unwrap_or(-1) } else { -1 };
        let old = std::mem::replace(&mut d.wfd, wto);
        if old >= 0 {
            let _ = sys::close_fd(old);
        }
        d.fd = to;
        d.drop_ahead();
        d.mode = n.mode | keep | if d.fd == 2 { SYNC } else { 0 };
        if n.path.is_some() || keep & STD == 0 {
            d.path = n.path.clone();
        }
        (d.lineno, d.ext, d.int) = (n.lineno, n.ext, n.int);
        if let Ok(p) = pos {
            let _ = sys::seek(to, p, 0);
        }
        d.look();
        // (as CRuby: a reopened STDOUT is a File from then on)
        let c = vm.real_class(vm.class_of(vm.arg(&a, 1)));
        let io = vm.arg(&a, 0);
        if !vm.classes[vm.class_of(io).0 as usize].is_singleton {
            vm.heap.set_class(io, c);
        }
        Ok(Value::NIL)
    });
    // (with flags it is what the mode says, `Mode__#__finish`, and nothing of before)
    // __io_reopen(io, path, flags or nil, perm): the descriptor of `io` is on that file from now on.
    vm.def_private(k, "__io_reopen", 4, |vm, a| {
        let path = path_arg(vm, &a, 1)?;
        let shut = vm.heap.external::<IoData>(vm.arg(&a, 0)).is_some_and(|d| d.is(CLOSED));
        if !shut {
            open_io(vm, vm.arg(&a, 0), 0)?;
            vm.io_flush(a.at(0), a.top())?;
        }
        let d = vm.heap.external::<IoData>(vm.arg(&a, 0)).expect("an IO");
        let new = vm.arg(&a, 2) != Value::NIL;
        let flags = if new {
            int(vm, &a, 2)? as i32
        } else {
            // (CRuby's rb_io_mode_oflags of the mode it has: a writer's file is made)
            match d.mode & (READABLE | WRITABLE | APPEND) {
                m if m & WRITABLE == 0 => 0,
                m => (if m & READABLE != 0 { 2 } else { 1 }) | if m & APPEND != 0 { sys::O_APPEND | 0o100 } else if m & READABLE == 0 { 0o1100 } else { 0 },
            }
        };
        let perm = int(vm, &a, 3)? as u32;
        let from = match open_path(vm, &path, flags, perm, a.top())? {
            Ok(fd) => fd,
            Err(e) => return open_error(vm, e, path.to_bytes()),
        };
        let d = vm.heap.external_mut::<IoData>(vm.arg(&a, 0)).expect("an IO");
        if d.fd < 0 {
            d.fd = from;
        } else {
            let r = sys::dup_to(from, d.fd, d.fd > 2);
            let _ = sys::close_fd(from);
            if let Err(e) = r {
                return errno_error(vm, crate::blop::errno_of(e) as i64, None, None);
            }
        }
        if d.wfd >= 0 {
            let _ = sys::close_fd(std::mem::replace(&mut d.wfd, -1));
        }
        d.drop_ahead();
        let keep = if new { STD | AUTOCLOSE } else { STD | AUTOCLOSE | SYNC | BINMODE | UNIVERSAL | CRLF | NO_LOOKUP };
        if new {
            (d.ext, d.int) = (None, None);
        }
        d.mode = d.mode & keep | mode_of(flags) | INITED;
        d.path = Some(path.into_bytes());
        d.look();
        // (as CRuby: a closed one has no mode left to keep)
        if shut && !new {
            d.set(READABLE | WRITABLE, false);
        }
        Ok(Value::NIL)
    });
    vm.def_private(k, "__io_waiting", 1, |vm, a| Ok(Value::bool(!open_io(vm, vm.arg(&a, 0), WRITABLE)?.wbuf.is_empty())));
}

/// What a copy has of `d` besides the descriptors.
fn like(d: &IoData) -> IoData {
    let mut c = IoData::default();
    (c.mode, c.lineno, c.path, c.pid) = (d.mode, d.lineno, d.path.clone(), d.pid);
    (c.ext, c.int, c.timeout) = (d.ext, d.int, d.timeout);
    c
}

/// A uid or gid: nil and -1 change nothing.
fn id_arg(v: Value) -> Option<u32> {
    if v.is_fixnum() && v.as_fixnum() != -1 { Some(v.as_fixnum() as u32) } else { None }
}

/// A time to wait (nil: for ever); too long a one is for ever as well.
fn seconds(vm: &mut Vm, v: Value) -> Result<Option<Duration>> {
    if v == Value::NIL {
        return Ok(None);
    }
    let f = if v.is_fixnum() { v.as_fixnum() as f64 } else { vm.float_of(v).unwrap_or(0.0) };
    Ok(Duration::try_from_secs_f64(f.max(0.0)).ok().filter(|d| d.as_secs() < 1 << 40))
}

/// nil, or the errno.
fn status(r: std::io::Result<()>) -> Result { Ok(r.map_or_else(|e| fix(crate::blop::errno_of(e) as i64), |()| Value::NIL)) }

/// The path operations of fileext.rb (`File.realpath`, `rename` ...): nil or the errno, as `__file_unlink`.
pub fn define_path_helpers(vm: &mut Vm) {
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::PermissionsExt;
    let k = ClassId::KERNEL;
    fn os(b: &std::ffi::CStr) -> &std::ffi::OsStr { std::ffi::OsStr::from_bytes(b.to_bytes()) }
    vm.def_private(k, "__file_realpath", 1, |vm, a| {
        let p = path_arg(vm, &a, 0)?;
        match std::fs::canonicalize(os(&p)) {
            Ok(r) => Ok(vm.new_external_string(r.as_os_str().as_bytes().to_vec())),
            Err(e) => status(Err(e)),
        }
    });
    vm.def_private(k, "__file_readlink", 1, |vm, a| {
        let p = path_arg(vm, &a, 0)?;
        match std::fs::read_link(os(&p)) {
            Ok(r) => Ok(vm.new_external_string(r.as_os_str().as_bytes().to_vec())),
            Err(e) => status(Err(e)),
        }
    });
    vm.def_private(k, "__file_rename", 2, |vm, a| {
        let (x, y) = (path_arg(vm, &a, 0)?, path_arg(vm, &a, 1)?);
        status(std::fs::rename(os(&x), os(&y)))
    });
    vm.def_private(k, "__file_symlink", 2, |vm, a| {
        let (x, y) = (path_arg(vm, &a, 0)?, path_arg(vm, &a, 1)?);
        status(std::os::unix::fs::symlink(os(&x), os(&y)))
    });
    vm.def_private(k, "__file_link", 2, |vm, a| {
        let (x, y) = (path_arg(vm, &a, 0)?, path_arg(vm, &a, 1)?);
        status(std::fs::hard_link(os(&x), os(&y)))
    });
    vm.def_private(k, "__file_chmod", 2, |vm, a| {
        let m = int(vm, &a, 0)?;
        let p = path_arg(vm, &a, 1)?;
        status(std::fs::set_permissions(os(&p), std::fs::Permissions::from_mode(m as u32)))
    });
    // __file_chown(uid, gid, path, the link itself)
    vm.def_private(k, "__file_chown", 4, |vm, a| {
        let (u, g) = (id_arg(vm.arg(&a, 0)), id_arg(vm.arg(&a, 1)));
        let p = path_arg(vm, &a, 2)?;
        status(if vm.arg(&a, 3).truthy() { std::os::unix::fs::lchown(os(&p), u, g) } else { std::os::unix::fs::chown(os(&p), u, g) })
    });
    vm.def_private(k, "__file_truncate", 2, |vm, a| {
        let p = path_arg(vm, &a, 0)?;
        let n = int(vm, &a, 1)?;
        if n < 0 {
            return Ok(fix(sys::EINVAL as i64));
        }
        status(sys::open_path(&p, 1, 0).and_then(|fd| {
            let r = sys::truncate(fd, n as u64);
            let _ = sys::close_fd(fd);
            r
        }))
    });
    // __file_utime(path, [atime, its ns, mtime, its ns] or nil: now, follow)
    vm.def_private(k, "__file_utime", 3, |vm, a| {
        let p = path_arg(vm, &a, 0)?;
        let t = match vm.array(vm.arg(&a, 1)) {
            Some(x) => {
                let n = |i: usize| x[i].as_fixnum();
                [sys::TimeSpec { sec: n(0), nsec: n(1) }, sys::TimeSpec { sec: n(2), nsec: n(3) }]
            }
            None => [sys::TimeSpec::NOW; 2],
        };
        status(sys::set_times(&p, &t, vm.arg(&a, 2).truthy()))
    });
    vm.def_private(k, "__file_mkfifo", 2, |vm, a| {
        let p = path_arg(vm, &a, 0)?;
        let m = int(vm, &a, 1)?;
        status(sys::make_fifo(&p, m as u32))
    });
    // __file_umask(mask or nil): what it was.
    vm.def_private(k, "__file_umask", 1, |vm, a| {
        let to = if vm.arg(&a, 0) == Value::NIL { None } else { Some(int(vm, &a, 0)? as u32) };
        let was = sys::set_umask(to.unwrap_or(0));
        if to.is_none() {
            sys::set_umask(was);
        }
        Ok(fix(was as i64))
    });
    // __file_access(path, 4 | 2 | 1, by the real ids)
    vm.def_private(k, "__file_access", 3, |vm, a| {
        let p = path_arg(vm, &a, 0)?;
        Ok(Value::bool(sys::access(&p, int(vm, &a, 1)? as i32, vm.arg(&a, 2).truthy())))
    });
    crate::dirglob::define(vm);
}
