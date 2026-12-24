//! IO objects: `STDIN` / `STDOUT` / `STDERR`, files, pipes and `IO.popen` children (docs/io.md).
//!
//! An IO is a heap object of `Kind::Io` that owns an `IoData`: its `File` (the fd), a read buffer
//! and the flags.  Writes go straight to the fd (no write buffer; `STDOUT` goes through `Vm::out`),
//! so nothing is lost at exit.  The fd is closed when the object is not copied by a collection
//! (`Drop`), as CRuby's finalizer does.  `IoData` holds no `Value`: the object is not traced.
//! The primitives (`__io_*`, defined when io.rb loads) raise the Errno / IOError themselves.

use crate::builtins::errno_class_of;
use crate::heap::Kind as HeapKind;
use crate::insn::intern;
use crate::value::{ClassId, Kind, Value};
use crate::vm::{Args, Result, Vm, err};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::os::fd::{AsRawFd, IntoRawFd};

pub const READABLE: i64 = 1;
pub const WRITABLE: i64 = 2;
pub const APPEND: i64 = 4;
pub const SYNC: i64 = 8;
pub const BINMODE: i64 = 16;
pub const AUTOCLOSE: i64 = 32;
pub const CLOSED: i64 = 64;
pub const INITED: i64 = 128;

macro_rules! iodata {
    ($($f:ident : $v:expr),* $(,)?) => {{
        let mut d = IoData::default();
        $( d.$f = $v; )*
        d
    }};
}

#[derive(Default)]
pub struct IoData {
    /// The fd; `None` once closed, and for `STDOUT` / `STDERR` (`std` 1, 2: written through `Vm::out` / stderr).
    pub file: Option<File>,
    /// The write end of a duplex `popen`.
    pub wfile: Option<File>,
    /// 1 `STDOUT`, 2 `STDERR`, 3 `STDIN` (a dup of fd 0): `fileno` is that number.
    pub std: u8,
    pub inited: bool,
    pub closed: bool,
    pub readable: bool,
    pub writable: bool,
    pub append: bool,
    pub autoclose: bool,
    pub sync: bool,
    pub binmode: bool,
    pub rbuf: Vec<u8>,
    pub rpos: usize,
    pub lineno: i64,
    pub path: Option<Vec<u8>>,
    pub enc: Option<Vec<u8>>,
    pub child: Option<std::process::Child>,
}

impl Drop for IoData {
    fn drop(&mut self) {
        if !self.autoclose {
            // `autoclose: false`: the fd belongs to someone else.
            for f in [self.file.take(), self.wfile.take()].into_iter().flatten() {
                let _ = f.into_raw_fd();
            }
        }
        if let Some(c) = &mut self.child {
            let _ = c.try_wait();
        }
    }
}

impl IoData {
    pub fn fd(&self) -> i64 {
        match self.std {
            1 | 2 => self.std as i64,
            3 => 0,
            _ => self.file.as_ref().or(self.wfile.as_ref()).map_or(-1, |f| f.as_raw_fd() as i64),
        }
    }

    pub fn flags(&self) -> i64 {
        let mut f = 0;
        for (b, bit) in [(self.readable, READABLE), (self.writable, WRITABLE), (self.append, APPEND), (self.sync, SYNC), (self.binmode, BINMODE), (self.autoclose, AUTOCLOSE), (self.closed, CLOSED), (self.inited, INITED)] {
            if b {
                f |= bit;
            }
        }
        f
    }

    fn unread(&self) -> usize { self.rbuf.len() - self.rpos }

    /// `f` on the fd this IO reads (writes, for a write end); None if closed.
    fn with_fd<R>(&self, f: impl FnOnce(std::os::fd::BorrowedFd) -> R) -> Option<R> {
        use std::os::fd::AsFd;
        match self.std {
            1 => Some(f(std::io::stdout().as_fd())),
            2 => Some(f(std::io::stderr().as_fd())),
            3 => Some(f(std::io::stdin().as_fd())),
            _ => self.file.as_ref().or(self.wfile.as_ref()).map(|x| f(x.as_fd())),
        }
    }

    /// Reads more into the buffer; 0 at the end of the file.  (A signal while it waits: Err(Interrupted), docs/interrupts.md.)
    fn fill(&mut self) -> std::io::Result<usize> {
        if self.rpos == self.rbuf.len() {
            self.rbuf.clear();
            self.rpos = 0;
        }
        let Some(f) = self.file.as_mut() else { return Ok(0) };
        // Waits for input; a signal that comes meanwhile ends it (the caller serves it and reads again).
        while !crate::signal_os::wait_fd(std::os::fd::AsFd::as_fd(f), 1, None) {
            if crate::interrupt::came() {
                return Err(std::io::ErrorKind::Interrupted.into());
            }
        }
        let old = self.rbuf.len();
        self.rbuf.resize(old + 16384, 0);
        loop {
            match f.read(&mut self.rbuf[old..]) {
                Ok(n) => {
                    self.rbuf.truncate(old + n);
                    return Ok(n);
                }
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(e) => {
                    self.rbuf.truncate(old);
                    return Err(e);
                }
            }
        }
    }

    pub fn read_n(&mut self, n: usize) -> std::io::Result<Vec<u8>> {
        while self.unread() < n {
            if self.fill()? == 0 {
                break;
            }
        }
        let k = n.min(self.unread());
        let out = self.rbuf[self.rpos..self.rpos + k].to_vec();
        self.rpos += k;
        Ok(out)
    }

    pub fn read_all(&mut self) -> std::io::Result<Vec<u8>> {
        while self.fill()? != 0 {}
        let out = self.rbuf[self.rpos..].to_vec();
        self.rpos = self.rbuf.len();
        Ok(out)
    }

    /// Whatever is there, after waiting for at least one byte (`readpartial`); empty at the end of the file.
    pub fn read_partial(&mut self, n: usize) -> std::io::Result<Vec<u8>> {
        if n == 0 {
            return Ok(Vec::new());
        }
        if self.unread() == 0 {
            self.fill()?;
        }
        let k = n.min(self.unread());
        let out = self.rbuf[self.rpos..self.rpos + k].to_vec();
        self.rpos += k;
        Ok(out)
    }

    pub fn eof(&mut self) -> std::io::Result<bool> {
        if self.unread() > 0 {
            return Ok(false);
        }
        Ok(self.fill()? == 0)
    }

    /// One line: up to and including `sep` (`None`: the rest; empty: paragraph mode), at most `limit` bytes.
    pub fn gets(&mut self, sep: Option<&[u8]>, limit: Option<usize>, chomp: bool) -> std::io::Result<Option<Vec<u8>>> {
        let para = sep.is_some_and(<[u8]>::is_empty);
        if para {
            // Leading newlines are skipped.
            loop {
                if self.unread() == 0 && self.fill()? == 0 {
                    break;
                }
                if self.rbuf[self.rpos] == b'\n' {
                    self.rpos += 1;
                } else {
                    break;
                }
            }
        }
        let sep: Option<&[u8]> = if para { Some(b"\n\n") } else { sep };
        let mut scanned = 0;
        let end = loop {
            let data = &self.rbuf[self.rpos..];
            if let Some(s) = sep {
                if let Some(i) = find(&data[scanned.min(data.len())..], s) {
                    break Some(scanned.min(data.len()) + i + s.len());
                }
                scanned = data.len().saturating_sub(s.len() - 1);
            }
            if limit.is_some_and(|l| data.len() >= l) {
                break None;
            }
            if self.fill()? == 0 {
                break None;
            }
        };
        let avail = self.unread();
        if avail == 0 {
            return Ok(None);
        }
        let mut n = end.unwrap_or(avail);
        if let Some(l) = limit {
            if l < n {
                n = l;
                // Not in the middle of a UTF-8 character.
                if !self.binmode {
                    while n < avail && self.rbuf[self.rpos + n] & 0xC0 == 0x80 && n < l + 3 {
                        n += 1;
                    }
                }
            }
        }
        if n == 0 {
            return Ok(Some(Vec::new()));
        }
        let mut line = self.rbuf[self.rpos..self.rpos + n].to_vec();
        self.rpos += n;
        if para {
            while self.unread() > 0 || self.fill()? > 0 {
                if self.rbuf[self.rpos] == b'\n' {
                    self.rpos += 1;
                } else {
                    break;
                }
            }
        }
        if chomp {
            if let Some(s) = sep {
                if line.ends_with(s) {
                    line.truncate(line.len() - s.len());
                    if s == b"\n" && line.ends_with(b"\r") {
                        line.pop();
                    }
                }
            }
        }
        Ok(Some(line))
    }

    pub fn unget(&mut self, bytes: &[u8]) {
        if self.rpos >= bytes.len() {
            self.rpos -= bytes.len();
            self.rbuf[self.rpos..self.rpos + bytes.len()].copy_from_slice(bytes);
        } else {
            let mut nb = bytes.to_vec();
            nb.extend_from_slice(&self.rbuf[self.rpos..]);
            self.rbuf = nb;
            self.rpos = 0;
        }
    }

    pub fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
        let to = match to {
            SeekFrom::Current(n) => SeekFrom::Current(n - self.unread() as i64),
            t => t,
        };
        let Some(f) = self.file.as_mut().or(self.wfile.as_mut()) else { return Err(std::io::Error::from_raw_os_error(9)) };
        let r = f.seek(to)?;
        self.rbuf.clear();
        self.rpos = 0;
        Ok(r)
    }

    pub fn tell(&mut self) -> std::io::Result<u64> {
        let un = self.unread() as u64;
        let Some(f) = self.file.as_mut().or(self.wfile.as_mut()) else { return Err(std::io::Error::from_raw_os_error(9)) };
        Ok(f.stream_position()?.saturating_sub(un))
    }

    /// Writes to the fd; the data read ahead is given back first (the file position is where the program is).
    pub fn write_fd(&mut self, bytes: &[u8]) -> std::io::Result<()> {
        if self.unread() > 0 && self.wfile.is_none() {
            let back = -(self.unread() as i64);
            if let Some(f) = self.file.as_mut() {
                let _ = f.seek(SeekFrom::Current(back));
            }
            self.rbuf.clear();
            self.rpos = 0;
        }
        match self.wfile.as_mut().or(self.file.as_mut()) {
            Some(f) => f.write_all(bytes),
            None => Err(std::io::Error::from_raw_os_error(9)),
        }
    }

    /// Closes the fds; the child of a `popen` is waited for: its raw wait status.
    pub fn close(&mut self) -> Option<(u32, i32)> {
        use std::os::unix::process::ExitStatusExt;
        let mut c = self.close_fds()?;
        let pid = c.id();
        c.wait().ok().map(|s| (pid, s.into_raw()))
    }

    /// Closes the fds and gives back the child of a `popen`, not yet waited for.
    pub fn close_fds(&mut self) -> Option<std::process::Child> {
        self.closed = true;
        self.rbuf.clear();
        self.rpos = 0;
        if !self.autoclose {
            for f in [self.file.take(), self.wfile.take()].into_iter().flatten() {
                let _ = f.into_raw_fd();
            }
        } else {
            self.file = None;
            self.wfile = None;
        }
        self.child.take()
    }
}

fn find(h: &[u8], n: &[u8]) -> Option<usize> {
    if n.len() == 1 {
        return h.iter().position(|&c| c == n[0]);
    }
    h.windows(n.len()).position(|w| w == n)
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

fn io_err<T>(vm: &Vm, class: &str, msg: &str) -> Result<T> { err(class_named(vm, class), msg) }

pub(crate) fn class_named(vm: &Vm, name: &str) -> ClassId {
    match vm.classes[ClassId::OBJECT.0 as usize].constants.get(&intern(name)).map(|v| v.kind()) {
        Some(Kind::Class(c)) => c,
        _ => ClassId::STANDARD_ERROR,
    }
}

/// A read that failed: `io_fread - path`, as CRuby's message.
fn read_err<T>(vm: &mut Vm, io: Value, e: &std::io::Error) -> Result<T> {
    let path = vm.heap.external::<IoData>(io).and_then(|d| d.path.clone());
    os_err(vm, e, Some("io_fread"), path.as_deref())
}

fn os_err<T>(vm: &mut Vm, e: &std::io::Error, func: Option<&str>, detail: Option<&[u8]>) -> Result<T> { errno_error(vm, e.raw_os_error().unwrap_or(5) as i64, func, detail) }

/// The IoData of `v`; an IOError if it was not initialized (`IO.allocate`) or is closed.
pub(crate) fn open_io<'a>(vm: &'a mut Vm, v: Value) -> Result<&'a mut IoData> {
    if vm.heap.external::<IoData>(v).is_none() {
        return err(ClassId::TYPE_ERROR, "wrong argument type (expected IO)");
    }
    let (inited, closed) = {
        let d = vm.heap.external::<IoData>(v).unwrap();
        (d.inited, d.closed)
    };
    if !inited {
        return io_err(vm, "IOError", "uninitialized stream");
    }
    if closed {
        return io_err(vm, "IOError", "closed stream");
    }
    Ok(vm.heap.external_mut::<IoData>(v).unwrap())
}

pub(crate) fn reader<'a>(vm: &'a mut Vm, v: Value) -> Result<&'a mut IoData> {
    let d = open_io(vm, v)?;
    if !d.readable {
        return io_err(vm, "IOError", "not opened for reading");
    }
    Ok(vm.heap.external_mut::<IoData>(v).unwrap())
}

pub(crate) fn writer<'a>(vm: &'a mut Vm, v: Value) -> Result<&'a mut IoData> {
    let d = open_io(vm, v)?;
    if !d.writable {
        return io_err(vm, "IOError", "not opened for writing");
    }
    Ok(vm.heap.external_mut::<IoData>(v).unwrap())
}

/// Writes `bytes` to the IO `o`: `STDOUT` through `Vm::out`, `STDERR` after it, the others to their fd.
pub(crate) fn write_to(vm: &mut Vm, o: Value, bytes: &[u8]) -> Result<()> {
    let d = writer(vm, o)?;
    match d.std {
        1 => {
            vm.out.write_all(bytes).ok();
            Ok(())
        }
        2 => {
            vm.flush_out();
            std::io::stderr().write_all(bytes).ok();
            Ok(())
        }
        _ => match d.write_fd(bytes) {
            Ok(()) => Ok(()),
            Err(e) => os_err(vm, &e, None, None),
        },
    }
}

/// The three standard streams, as roots `base`, `base + 1`, `base + 2` (STDIN, STDOUT, STDERR); the caller pops them.
/// `STDIN` is a dup of fd 0 (closing it does not close fd 0).
pub(crate) fn std_streams(vm: &mut Vm, io: ClassId) -> usize {
    use std::os::fd::AsFd;
    let base = vm.ec.roots.len();
    for (std, name) in [(3u8, "<STDIN>"), (1, "<STDOUT>"), (2, "<STDERR>")] {
        let file = if std == 3 { std::io::stdin().as_fd().try_clone_to_owned().ok().map(File::from) } else { None };
        let d = iodata! { file: file, std: std, inited: true, readable: std == 3, writable: std != 3, autoclose: true, sync: std == 2, path: Some(name.as_bytes().to_vec()) };
        let v = vm.new_external(io, d);
        vm.push_root(v);
    }
    base
}

// ---- the primitives of io.rb -------------------------------------------------------------

fn fix(n: i64) -> Value { Value::fixnum(n).unwrap() }

fn int(vm: &Vm, a: &Args, i: usize) -> Result<i64> {
    let v = vm.arg(a, i);
    if v.is_fixnum() { Ok(v.as_fixnum()) } else { err(ClassId::TYPE_ERROR, "no implicit conversion into Integer") }
}

/// Leaves the heap's borrow before the result is allocated: the bytes are Rust values by then.
fn str_or_nil(vm: &mut Vm, b: Option<Vec<u8>>) -> Value { b.map_or(Value::NIL, |b| vm.new_string(b)) }

/// Runs the reading `$body` on the IO that is argument 0, again after the handlers of a signal that came while it waited
/// (`IoData::fill` gives back Interrupted; docs/interrupts.md "waiting builtins").  The IO is read again: a handler allocates.
macro_rules! intr {
    ($vm:ident, $a:ident, |$d:ident| $body:expr) => {
        loop {
            let $d = reader($vm, $vm.arg(&$a, 0))?;
            match $body {
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => $vm.check_ints_at($a.top())?,
                r => break r,
            }
        }
    };
}

pub fn define_helpers(vm: &mut Vm) {
    use std::os::unix::ffi::OsStrExt;
    let k = ClassId::KERNEL;
    // __io_open(io, path, flags, perm): the file `path` opened as `open(2)` flags say.
    vm.def_private(k, "__io_open", 4, |vm, a| {
        use std::os::unix::fs::OpenOptionsExt;
        let (io, path) = (vm.arg(&a, 0), vm.bytes_arg(&a, 1)?);
        let (flags, perm) = (int(vm, &a, 2)?, int(vm, &a, 3)?);
        let acc = flags & 3;
        let mut o = std::fs::OpenOptions::new();
        o.read(acc == 0 || acc == 2).write(acc == 1 || acc == 2 && flags & 1024 == 0);
        if flags & 1024 != 0 {
            o.append(true);
        }
        if flags & 64 != 0 {
            if flags & 128 != 0 { o.create_new(true) } else { o.create(true) };
        }
        if flags & 512 != 0 {
            o.truncate(true);
        }
        o.custom_flags((flags & !(3 | 64 | 128 | 512 | 1024)) as i32).mode(perm as u32);
        match o.open(std::ffi::OsStr::from_bytes(&path)) {
            Ok(f) => {
                let Some(d) = vm.heap.external_mut::<IoData>(io) else { return err(ClassId::TYPE_ERROR, "wrong argument type (expected IO)") };
                *d = iodata! { file: Some(f), inited: true, readable: acc != 1, writable: acc != 0, append: flags & 1024 != 0, autoclose: true, path: Some(path) };
                Ok(Value::NIL)
            }
            Err(e) => os_err(vm, &e, Some("rb_sysopen"), Some(&path)),
        }
    });
    // __io_fdopen(io, fd, flags, autoclose, path): an IO on an fd the program has.
    vm.def_private(k, "__io_fdopen", 5, |vm, a| {
        let io = vm.arg(&a, 0);
        let (fd, flags) = (int(vm, &a, 1)?, int(vm, &a, 2)?);
        let autoclose = vm.arg(&a, 3).truthy();
        let path = vm.string_bytes(vm.arg(&a, 4)).map(<[u8]>::to_vec);
        let acc = flags & 3;
        let mut d = iodata! { inited: true, readable: acc != 1, writable: acc != 0, append: flags & 1024 != 0, autoclose: autoclose, path: path };
        match fd {
            1 | 2 => d.std = fd as u8,
            _ => match crate::io_fd::file_from_fd(fd) {
                Some(f) => d.file = Some(f),
                None => return errno_error(vm, 9, None, None),
            },
        }
        let Some(slot) = vm.heap.external_mut::<IoData>(io) else { return err(ClassId::TYPE_ERROR, "wrong argument type (expected IO)") };
        *slot = d;
        Ok(Value::NIL)
    });
    // __io_dupfd(io): a new fd (dup(2)) of the IO's file, for IO#dup.
    vm.def_private(k, "__io_dupfd", 1, |vm, a| {
        use std::os::fd::{AsFd, IntoRawFd};
        let d = open_io(vm, vm.arg(&a, 0))?;
        let r = match d.std {
            1 => std::io::stdout().as_fd().try_clone_to_owned(),
            2 => std::io::stderr().as_fd().try_clone_to_owned(),
            3 => std::io::stdin().as_fd().try_clone_to_owned(),
            _ => match d.file.as_ref().or(d.wfile.as_ref()) {
                Some(f) => f.as_fd().try_clone_to_owned(),
                None => return errno_error(vm, 9, None, None),
            },
        };
        match r {
            Ok(fd) => Ok(fix(fd.into_raw_fd() as i64)),
            Err(e) => errno_error(vm, e.raw_os_error().unwrap_or(5) as i64, None, None),
        }
    });
    vm.def_private(k, "__io_flags", 1, |vm, a| {
        let d = vm.heap.external::<IoData>(vm.arg(&a, 0));
        Ok(fix(d.map_or(0, IoData::flags)))
    });
    vm.def_private(k, "__io_setflag", 3, |vm, a| {
        let bit = int(vm, &a, 1)?;
        let on = vm.arg(&a, 2).truthy();
        if let Some(d) = vm.heap.external_mut::<IoData>(vm.arg(&a, 0)) {
            match bit {
                SYNC => d.sync = on,
                BINMODE => d.binmode = on,
                AUTOCLOSE => d.autoclose = on,
                _ => {}
            }
        }
        Ok(Value::NIL)
    });
    vm.def_private(k, "__io_fd", 1, |vm, a| {
        let d = open_io(vm, vm.arg(&a, 0))?;
        Ok(fix(d.fd()))
    });
    // __io_ready(io, events, ms): true if readable (1) / writable (4) within ms (-1: wait); buffered input counts.
    // A signal that comes while it waits is served here (docs/interrupts.md).
    vm.def_private(k, "__io_ready", 3, |vm, a| {
        let events = int(vm, &a, 1)? as i16;
        let ms = int(vm, &a, 2)?;
        let deadline = (ms >= 0).then(|| std::time::Instant::now() + std::time::Duration::from_millis(ms as u64));
        loop {
            let d = open_io(vm, vm.arg(&a, 0))?;
            if events == 1 && d.unread() > 0 {
                return Ok(Value::TRUE);
            }
            if ms == 0 {
                return Ok(Value::bool(d.with_fd(|fd| crate::signal_os::ready_now(fd, events)).unwrap_or(false)));
            }
            let left = deadline.map(|t| t.saturating_duration_since(std::time::Instant::now()));
            if d.with_fd(|fd| crate::signal_os::wait_fd(fd, events, left)).unwrap_or(false) {
                return Ok(Value::TRUE);
            }
            if crate::interrupt::came() {
                vm.check_ints_at(a.top())?;
            }
            if deadline.is_some_and(|t| std::time::Instant::now() >= t) {
                return Ok(Value::FALSE);
            }
        }
    });
    vm.def_private(k, "__io_path", 1, |vm, a| {
        let p = vm.heap.external::<IoData>(vm.arg(&a, 0)).and_then(|d| d.path.clone());
        Ok(str_or_nil(vm, p))
    });
    vm.def_private(k, "__io_set_path", 2, |vm, a| {
        let p = vm.string_bytes(vm.arg(&a, 1)).map(<[u8]>::to_vec);
        if let Some(d) = vm.heap.external_mut::<IoData>(vm.arg(&a, 0)) {
            d.path = p;
        }
        Ok(Value::NIL)
    });
    vm.def_private(k, "__io_enc", 1, |vm, a| {
        let p = vm.heap.external::<IoData>(vm.arg(&a, 0)).and_then(|d| d.enc.clone());
        Ok(str_or_nil(vm, p))
    });
    vm.def_private(k, "__io_set_enc", 2, |vm, a| {
        let p = vm.string_bytes(vm.arg(&a, 1)).map(<[u8]>::to_vec);
        if let Some(d) = vm.heap.external_mut::<IoData>(vm.arg(&a, 0)) {
            d.enc = p;
        }
        Ok(Value::NIL)
    });
    // __io_lineno(io) / __io_set_lineno(io, n)
    vm.def_private(k, "__io_lineno", 1, |vm, a| Ok(fix(open_io(vm, vm.arg(&a, 0))?.lineno)));
    vm.def_private(k, "__io_set_lineno", 2, |vm, a| {
        let n = int(vm, &a, 1)?;
        open_io(vm, vm.arg(&a, 0))?.lineno = n;
        Ok(Value::NIL)
    });
    // __io_read(io, n): n bytes (nil at the end of the file), or (n nil) the rest.
    vm.def_private(k, "__io_read", 2, |vm, a| {
        let n = vm.arg(&a, 1);
        let r = if n == Value::NIL {
            intr!(vm, a, |d| d.read_all())
        } else {
            let n = int(vm, &a, 1)?;
            if n < 0 {
                return err(ClassId::ARGUMENT_ERROR, format!("negative length {n} given"));
            }
            intr!(vm, a, |d| d.read_n(n as usize))
        };
        let io = vm.arg(&a, 0);
        let n = vm.arg(&a, 1);
        match r {
            Ok(b) if b.is_empty() && n != Value::NIL && n.as_fixnum() > 0 => Ok(Value::NIL),
            Ok(b) => Ok(vm.new_string(b)),
            Err(e) => read_err(vm, io, &e),
        }
    });
    vm.def_private(k, "__io_readpartial", 2, |vm, a| {
        let n = int(vm, &a, 1)?;
        if n < 0 {
            return err(ClassId::ARGUMENT_ERROR, format!("negative length {n} given"));
        }
        let r = intr!(vm, a, |d| d.read_partial(n as usize));
        match r {
            Ok(b) if b.is_empty() && n > 0 => Ok(Value::NIL),
            Ok(b) => Ok(vm.new_string(b)),
            Err(e) => os_err(vm, &e, None, None),
        }
    });
    // __io_gets(io, sep, limit, chomp): sep is a String or nil (the rest); limit an Integer or nil.
    vm.def_private(k, "__io_gets", 4, |vm, a| {
        let sep = vm.string_bytes(vm.arg(&a, 1)).map(<[u8]>::to_vec);
        let limit = if vm.arg(&a, 2) == Value::NIL { None } else { Some(int(vm, &a, 2)?.max(0) as usize) };
        let chomp = vm.arg(&a, 3).truthy();
        let r = intr!(vm, a, |d| d.gets(sep.as_deref(), limit, chomp));
        let io = vm.arg(&a, 0);
        match r {
            Ok(Some(b)) => {
                let d = vm.heap.external_mut::<IoData>(io).unwrap();
                d.lineno += 1;
                let n = d.lineno;
                vm.set_global(intern("$."), fix(n));
                Ok(vm.new_string(b))
            }
            Ok(None) => Ok(Value::NIL),
            Err(e) => os_err(vm, &e, None, None),
        }
    });
    vm.def_private(k, "__io_getbyte", 1, |vm, a| {
        match intr!(vm, a, |d| d.read_n(1)) {
            Ok(b) => Ok(b.first().map_or(Value::NIL, |&c| fix(c as i64))),
            Err(e) => os_err(vm, &e, None, None),
        }
    });
    // One character: a UTF-8 sequence unless binmode.
    vm.def_private(k, "__io_getc", 1, |vm, a| {
        let r = intr!(vm, a, |d| (|| {
            let first = d.read_n(1)?;
            let Some(&c) = first.first() else { return Ok(None) };
            let extra = if d.binmode { 0 } else if c >= 0xF0 { 3 } else if c >= 0xE0 { 2 } else if c >= 0xC0 { 1 } else { 0 };
            let mut s = first;
            for _ in 0..extra {
                // Only continuation bytes belong to it.
                if d.eof()? || d.rbuf[d.rpos] & 0xC0 != 0x80 {
                    break;
                }
                s.extend(d.read_n(1)?);
            }
            Ok::<_, std::io::Error>(Some(s))
        })());
        match r {
            Ok(b) => Ok(str_or_nil(vm, b)),
            Err(e) => os_err(vm, &e, None, None),
        }
    });
    vm.def_private(k, "__io_unget", 2, |vm, a| {
        let b = vm.bytes_arg(&a, 1)?;
        reader(vm, vm.arg(&a, 0))?.unget(&b);
        Ok(Value::NIL)
    });
    vm.def_private(k, "__io_eof", 1, |vm, a| {
        match intr!(vm, a, |d| d.eof()) {
            Ok(b) => Ok(Value::bool(b)),
            Err(e) => os_err(vm, &e, None, None),
        }
    });
    vm.def_private(k, "__io_seek", 3, |vm, a| {
        let (off, whence) = (int(vm, &a, 1)?, int(vm, &a, 2)?);
        let to = match whence {
            0 => SeekFrom::Start(off.max(0) as u64),
            1 => SeekFrom::Current(off),
            2 => SeekFrom::End(off),
            _ => return errno_error(vm, 22, None, None),
        };
        if whence == 0 && off < 0 {
            return errno_error(vm, 22, None, None);
        }
        let d = open_io(vm, vm.arg(&a, 0))?;
        match d.seek(to) {
            Ok(p) => Ok(fix(p as i64)),
            Err(e) => {
                let path = d.path.clone();
                os_err(vm, &e, None, path.as_deref())
            }
        }
    });
    vm.def_private(k, "__io_tell", 1, |vm, a| {
        let d = open_io(vm, vm.arg(&a, 0))?;
        match d.tell() {
            Ok(p) => Ok(fix(p as i64)),
            Err(e) => os_err(vm, &e, None, None),
        }
    });
    // __io_close(io): nil, or [pid, raw wait status] of a popen child.
    vm.def_private(k, "__io_close", 1, |vm, a| {
        let io = vm.arg(&a, 0);
        let Some(d) = vm.heap.external_mut::<IoData>(io) else { return err(ClassId::TYPE_ERROR, "wrong argument type (expected IO)") };
        if d.closed || !d.inited {
            return Ok(Value::NIL);
        }
        if d.std == 1 {
            vm.flush_out();
        }
        let d = vm.heap.external_mut::<IoData>(io).unwrap();
        let Some(mut ch) = d.close_fds() else { return Ok(Value::NIL) };
        use std::os::unix::process::ExitStatusExt;
        let pid = ch.id();
        loop {
            match ch.try_wait() {
                Ok(Some(st)) => return Ok(vm.new_array(vec![fix(pid as i64), fix(st.into_raw() as i64)])),
                Ok(None) => {
                    if crate::interrupt::came() && let Err(e) = vm.check_ints_at(a.top()) {
                        vm.children.push(ch);
                        return Err(e);
                    }
                    crate::signal_os::sleep(Some(std::time::Duration::from_millis(1)));
                }
                Err(_) => return Ok(Value::NIL),
            }
        }
    });
    // __io_close_write(io): the write end of a duplex popen.
    vm.def_private(k, "__io_close_write", 1, |vm, a| {
        let d = open_io(vm, vm.arg(&a, 0))?;
        if d.wfile.take().is_some() {
            d.writable = false;
        }
        Ok(Value::NIL)
    });
    vm.def_private(k, "__io_flush", 1, |vm, a| {
        let io = vm.arg(&a, 0);
        let d = open_io(vm, io)?;
        if d.std == 1 {
            vm.flush_out();
        } else if let Some(f) = d.wfile.as_mut().or(d.file.as_mut()) {
            f.flush().ok();
        }
        Ok(Value::NIL)
    });
    vm.def_private(k, "__io_fsync", 2, |vm, a| {
        let io = vm.arg(&a, 0);
        let data_only = vm.arg(&a, 1).truthy();
        let d = open_io(vm, io)?;
        if d.std == 1 {
            vm.flush_out();
            return Ok(fix(0));
        }
        let r = match d.wfile.as_ref().or(d.file.as_ref()) {
            Some(f) if data_only => f.sync_data(),
            Some(f) => f.sync_all(),
            None => Ok(()),
        };
        match r {
            Ok(()) => Ok(fix(0)),
            Err(e) => os_err(vm, &e, None, None),
        }
    });
    // __io_flock(io, op): 0, or false (LOCK_NB and it would block).
    vm.def_private(k, "__io_flock", 2, |vm, a| {
        use std::fs::TryLockError;
        let op = int(vm, &a, 1)?;
        loop {
            let d = open_io(vm, vm.arg(&a, 0))?;
            let Some(f) = d.file.as_ref().or(d.wfile.as_ref()) else { return errno_error(vm, 9, None, None) };
            let r = match op & 3 | op & 8 {
                1 => f.try_lock_shared(),
                2 => f.try_lock(),
                8 => f.unlock().map_err(TryLockError::Error),
                _ => return errno_error(vm, 22, None, None),
            };
            match r {
                Ok(()) => return Ok(fix(0)),
                Err(TryLockError::WouldBlock) if op & 4 != 0 => return Ok(Value::FALSE),
                // Waits in slices: a signal's handler runs between them.
                Err(TryLockError::WouldBlock) => {
                    vm.check_ints_at(a.top())?;
                    crate::signal_os::sleep(Some(std::time::Duration::from_millis(1)));
                }
                Err(TryLockError::Error(e)) => return os_err(vm, &e, None, None),
            }
        }
    });
    vm.def_private(k, "__io_truncate", 2, |vm, a| {
        let n = int(vm, &a, 1)?;
        let d = open_io(vm, vm.arg(&a, 0))?;
        let Some(f) = d.file.as_ref().or(d.wfile.as_ref()) else { return errno_error(vm, 9, None, None) };
        match f.set_len(n.max(0) as u64) {
            Ok(()) => Ok(fix(0)),
            Err(e) => os_err(vm, &e, None, None),
        }
    });
    // __io_stat(io): as __file_stat's Array.
    vm.def_private(k, "__io_stat", 1, |vm, a| {
        let d = open_io(vm, vm.arg(&a, 0))?;
        let m = match d.std {
            1 | 2 => std::fs::metadata(if d.std == 1 { "/dev/stdout" } else { "/dev/stderr" }),
            _ => match d.file.as_ref().or(d.wfile.as_ref()) {
                Some(f) => f.metadata(),
                None => return errno_error(vm, 9, None, None),
            },
        };
        match m {
            Ok(m) => crate::builtins::stat_array(vm, &m),
            Err(e) => os_err(vm, &e, None, None),
        }
    });
    vm.def_private(k, "__io_isatty", 1, |vm, a| {
        use std::io::IsTerminal;
        let d = open_io(vm, vm.arg(&a, 0))?;
        Ok(Value::bool(match d.std {
            1 => std::io::stdout().is_terminal(),
            2 => std::io::stderr().is_terminal(),
            _ => d.file.as_ref().is_some_and(|f| f.is_terminal()),
        }))
    });
    // __io_pipe(r, w): the two IOs are made by the caller (allocate).
    vm.def_private(k, "__io_pipe", 2, |vm, a| {
        let (r, w) = (vm.arg(&a, 0), vm.arg(&a, 1));
        let (pr, pw) = match std::io::pipe() {
            Ok(p) => p,
            Err(e) => return os_err(vm, &e, None, None),
        };
        let mk = |file: File, readable: bool| iodata! { file: Some(file), inited: true, readable: readable, writable: !readable, autoclose: true, sync: !readable };
        *vm.heap.external_mut::<IoData>(r).unwrap() = mk(File::from(std::os::fd::OwnedFd::from(pr)), true);
        *vm.heap.external_mut::<IoData>(w).unwrap() = mk(File::from(std::os::fd::OwnedFd::from(pw)), false);
        Ok(Value::NIL)
    });
    // __io_popen(io, argv, shell, mode, env): argv is an Array of Strings (a String with `shell` true goes to sh -c).
    vm.def_private(k, "__io_popen", 5, |vm, a| {
        use std::process::{Command, Stdio};
        let io = vm.arg(&a, 0);
        let argv: Vec<Vec<u8>> = match vm.array(vm.arg(&a, 1)).map(|xs| xs.iter().map(|&x| vm.string_bytes(x).map(<[u8]>::to_vec)).collect::<Option<Vec<_>>>()) {
            Some(Some(v)) => v,
            _ => return err(ClassId::TYPE_ERROR, "popen needs an Array of Strings"),
        };
        let shell = vm.arg(&a, 2).truthy();
        let mode = int(vm, &a, 3)?;
        let (rd, wr) = (mode & 3 != 1, mode & 3 != 0);
        if argv.is_empty() {
            return errno_error(vm, 2, None, None);
        }
        vm.flush_out();
        let mut c = if shell {
            let mut c = Command::new("/bin/sh");
            c.arg("-c").arg(std::ffi::OsStr::from_bytes(&argv[0]));
            c
        } else {
            let mut c = Command::new(std::ffi::OsStr::from_bytes(&argv[0]));
            c.args(argv[1..].iter().map(|x| std::ffi::OsStr::from_bytes(x)));
            c
        };
        // env: [name, value or nil, ...]
        if let Some(env) = vm.array(vm.arg(&a, 4)) {
            for kv in env.chunks(2) {
                let k = vm.string_bytes(kv[0]).map(<[u8]>::to_vec).unwrap_or_default();
                match kv.get(1).and_then(|&v| vm.string_bytes(v)) {
                    Some(v) => c.env(std::ffi::OsStr::from_bytes(&k), std::ffi::OsStr::from_bytes(v)),
                    None => c.env_remove(std::ffi::OsStr::from_bytes(&k)),
                };
            }
        }
        c.stdin(if wr { Stdio::piped() } else { Stdio::inherit() }).stdout(if rd { Stdio::piped() } else { Stdio::inherit() });
        let mut child = match c.spawn() {
            Ok(ch) => ch,
            Err(e) => return os_err(vm, &e, None, Some(&argv[0])),
        };
        let file = child.stdout.take().map(|o| File::from(std::os::fd::OwnedFd::from(o)));
        let wfile = child.stdin.take().map(|o| File::from(std::os::fd::OwnedFd::from(o)));
        let pid = child.id() as i64;
        let d = iodata! { file: file, wfile: wfile, inited: true, readable: rd, writable: wr, autoclose: true, sync: true, child: Some(child) };
        *vm.heap.external_mut::<IoData>(io).unwrap() = d;
        Ok(fix(pid))
    });
    // __io_system(argv, shell, env): [pid, raw wait status], or the errno.
    vm.def_private(k, "__io_system", 3, |vm, a| {
        use std::os::unix::process::ExitStatusExt;
        use std::process::Command;
        let argv: Vec<Vec<u8>> = match vm.array(vm.arg(&a, 0)).map(|xs| xs.iter().map(|&x| vm.string_bytes(x).map(<[u8]>::to_vec)).collect::<Option<Vec<_>>>()) {
            Some(Some(v)) if !v.is_empty() => v,
            _ => return err(ClassId::TYPE_ERROR, "system needs an Array of Strings"),
        };
        let shell = vm.arg(&a, 1).truthy();
        vm.flush_out();
        let mut c = if shell {
            let mut c = Command::new("/bin/sh");
            c.arg("-c").arg(std::ffi::OsStr::from_bytes(&argv[0]));
            c
        } else {
            let mut c = Command::new(std::ffi::OsStr::from_bytes(&argv[0]));
            c.args(argv[1..].iter().map(|x| std::ffi::OsStr::from_bytes(x)));
            c
        };
        if let Some(env) = vm.array(vm.arg(&a, 2)) {
            for kv in env.chunks(2) {
                let k = vm.string_bytes(kv[0]).map(<[u8]>::to_vec).unwrap_or_default();
                match kv.get(1).and_then(|&v| vm.string_bytes(v)) {
                    Some(v) => c.env(std::ffi::OsStr::from_bytes(&k), std::ffi::OsStr::from_bytes(v)),
                    None => c.env_remove(std::ffi::OsStr::from_bytes(&k)),
                };
            }
        }
        match c.spawn() {
            Ok(mut ch) => {
                let pid = ch.id() as i64;
                loop {
                    match ch.try_wait() {
                        Ok(Some(st)) => return Ok(vm.new_array(vec![fix(pid), fix(st.into_raw() as i64)])),
                        Ok(None) => {
                            // A handler that raises leaves the child to itself (Vm::children), as xsh.
                            if crate::interrupt::came() && let Err(e) = vm.check_ints_at(a.top()) {
                                vm.children.push(ch);
                                return Err(e);
                            }
                            crate::signal_os::sleep(Some(std::time::Duration::from_millis(1)));
                        }
                        Err(e) => return Ok(fix(e.raw_os_error().unwrap_or(5) as i64)),
                    }
                }
            }
            Err(e) => Ok(fix(e.raw_os_error().unwrap_or(2) as i64)),
        }
    });
    vm.def_private(k, "__io_pid", 1, |vm, a| {
        let d = open_io(vm, vm.arg(&a, 0))?;
        Ok(d.child.as_ref().map_or(Value::NIL, |c| fix(c.id() as i64)))
    });
    vm.def_private(k, "__io_is_io", 1, |vm, a| Ok(Value::bool(vm.heap.is_a(vm.arg(&a, 0), HeapKind::Io))));
}

/// nil, or the errno.
fn status(r: std::io::Result<()>) -> Result {
    Ok(match r {
        Ok(()) => Value::NIL,
        Err(e) => fix(e.raw_os_error().unwrap_or(5) as i64),
    })
}

/// The path operations of fileext.rb (`File.realpath`, `rename` ...): nil or the errno, as `__file_unlink`.
pub fn define_path_helpers(vm: &mut Vm) {
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::PermissionsExt;
    let k = ClassId::KERNEL;
    fn os(b: &[u8]) -> &std::ffi::OsStr { std::ffi::OsStr::from_bytes(b) }
    vm.def_private(k, "__file_realpath", 1, |vm, a| {
        let p = vm.bytes_arg(&a, 0)?;
        match std::fs::canonicalize(os(&p)) {
            Ok(r) => Ok(vm.new_string(r.as_os_str().as_bytes().to_vec())),
            Err(e) => Ok(fix(e.raw_os_error().unwrap_or(5) as i64)),
        }
    });
    vm.def_private(k, "__file_readlink", 1, |vm, a| {
        let p = vm.bytes_arg(&a, 0)?;
        match std::fs::read_link(os(&p)) {
            Ok(r) => Ok(vm.new_string(r.as_os_str().as_bytes().to_vec())),
            Err(e) => Ok(fix(e.raw_os_error().unwrap_or(5) as i64)),
        }
    });
    vm.def_private(k, "__file_rename", 2, |vm, a| {
        let (x, y) = (vm.bytes_arg(&a, 0)?, vm.bytes_arg(&a, 1)?);
        status(std::fs::rename(os(&x), os(&y)))
    });
    vm.def_private(k, "__file_symlink", 2, |vm, a| {
        let (x, y) = (vm.bytes_arg(&a, 0)?, vm.bytes_arg(&a, 1)?);
        status(std::os::unix::fs::symlink(os(&x), os(&y)))
    });
    vm.def_private(k, "__file_link", 2, |vm, a| {
        let (x, y) = (vm.bytes_arg(&a, 0)?, vm.bytes_arg(&a, 1)?);
        status(std::fs::hard_link(os(&x), os(&y)))
    });
    vm.def_private(k, "__file_chmod", 2, |vm, a| {
        let m = int(vm, &a, 0)?;
        let p = vm.bytes_arg(&a, 1)?;
        status(std::fs::set_permissions(os(&p), std::fs::Permissions::from_mode(m as u32)))
    });
    vm.def_private(k, "__file_truncate", 2, |vm, a| {
        let p = vm.bytes_arg(&a, 0)?;
        let n = int(vm, &a, 1)?;
        status(std::fs::OpenOptions::new().write(true).open(os(&p)).and_then(|f| f.set_len(n.max(0) as u64)))
    });
    // __file_utime(path, atime, mtime) in seconds (Float or Integer); nil is "now".
    vm.def_private(k, "__file_utime", 3, |vm, a| {
        let p = vm.bytes_arg(&a, 0)?;
        let secs = |v: Value| -> Option<std::time::SystemTime> {
            let f = if v.is_fixnum() { v.as_fixnum() as f64 } else { vm.float_of(v).unwrap_or(0.0) };
            let d = std::time::Duration::try_from_secs_f64(f.abs()).ok()?;
            if f >= 0.0 { std::time::UNIX_EPOCH.checked_add(d) } else { std::time::UNIX_EPOCH.checked_sub(d) }
        };
        let when = |v: Value| if v == Value::NIL { Some(std::time::SystemTime::now()) } else { secs(v) };
        let (Some(at), Some(mt)) = (when(vm.arg(&a, 1)), when(vm.arg(&a, 2))) else {
            return err(ClassId::RANGE_ERROR, "time out of range".to_string());
        };
        status(std::fs::File::open(os(&p)).and_then(|f| f.set_times(std::fs::FileTimes::new().set_accessed(at).set_modified(mt))))
    });
    vm.def_private(k, "__file_mkfifo", 2, |vm, a| {
        let p = vm.bytes_arg(&a, 0)?;
        let m = int(vm, &a, 1)?;
        let Ok(c) = std::ffi::CString::new(p) else { return err(ClassId::ARGUMENT_ERROR, "string contains null byte".to_string()) };
        status(crate::io_fd::make_fifo(&c, m as u32))
    });
    crate::dirglob::define(vm);
}
