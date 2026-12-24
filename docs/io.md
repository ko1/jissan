# garuby: IO, File, Dir (rails1d, 2026-12-24)

Code: `src/io.rs` (the object and the primitives), `src/io.rb` (IO and File methods), `src/stdio.rs` (the class `IO`,
`STDIN` / `STDOUT` / `STDERR`, the stubs), `src/fileext.rb` (File's path methods, `File::Stat`, `FileTest`),
`src/dirext.rb` (Dir), `src/dirglob.rs` (`fnmatch`, `glob`, in Rust).

## The object

* An IO is a heap object of `Kind::Io` that owns an `IoData` (an `External`, like a Hash): the `File` (the fd), the read
  buffer (`rbuf`, `rpos`), the flags (readable, writable, append, sync, binmode, autoclose, closed), `lineno`, `path`, the
  external encoding's name, and the `Child` of a `popen`.  `IoData` holds no `Value`: `trace` has nothing to do.
  `IO.allocate` (and so `File.new`, `IO.new`, a subclass's `new`) makes one with `inited` false (`IOError: uninitialized stream`).
* `STDIN` / `STDOUT` / `STDERR` are IOs of the same class (`std` 3, 1, 2).  `STDOUT` writes through `Vm::out` and `STDERR`
  after flushing it, as before: the fast path of `Kernel#puts` (`redirected()` in builtins.rs) still tests the hidden
  `@__fd` of the object `$stdout` holds, and is the same code.  `STDIN` is a dup of fd 0.
* **Closing at GC**: `Drop for IoData` runs when the collector does not copy the object (the heap drops the boxes of the
  dead `External`s): the `File` drops, which closes the fd; `autoclose: false` gives the fd back with `into_raw_fd`
  (not closed).  A child of a `popen` is only `try_wait`ed.  Nothing is closed at process exit: the fds go with it.
* **Writes are not buffered** (the fd is written at each call), except `STDOUT`.  So nothing is lost at exit and no flush is
  needed before `system` / `popen` (they flush `Vm::out`).  CRuby buffers a file's writes (`File.write` then `File.read`
  of an unclosed file sees less there); a program that depends on that is not supported.  `flush` is a no-op for files,
  `fsync` is `sync_all`.  A write buffer with an exit flush is a todo (many small writes cost a syscall each).
* **Reads are buffered** (16 KiB): `gets`, `read(n)`, `readpartial`, `eof?`, `getc`, `ungetc` work on `rbuf`; `seek`, `pos`
  and a write take the read-ahead into account (a write gives the unread bytes back first).
* Errors are raised from Rust with CRuby's message (`No such file or directory @ rb_sysopen - path`; `@ io_fread` for a read).
  Errno classes: `Errno::X` for every Linux errno name is made at its first reference (builtins.rs `ERRNO_TABLE`).

## Loading

Starting costs `p 1` +61K instructions (the three objects, `IOError` and `EOFError`, five stubs).  `puts`, `print`, `write`, `<<`,
`sync`, `fileno`, `flush`, `inspect`, `putc` of an IO are made at the first call of one of them (as before).  Any other
method, `IO.new` / `File.new`, a class method (`File.open`, `IO.read`, `IO.popen`) or `Kernel#gets` / `open` / `system`
loads `io.rb` (`stdio::load_full`), which also defines the primitives (`__io_*`).  `File`'s path methods are in fileext.rb
(loaded by the first of them), `Dir`'s in dirext.rb.  `IO::TimeoutError`, `IO::WaitReadable` ... load io.rb at the first reference.

## Not done (todo)

* Encodings: a String read is UTF-8 (`read(n)` too: the bytes are kept, enc-1 gives them a binary encoding later).
* `IO.select` takes everything as ready; `read_nonblock` blocks; `reopen` takes a path only; no `fcntl`, `mkfifo`, `chown`.
* Waits follow docs/interrupts.md "waiting builtins": `IoData::fill` waits by `signal_os::wait_fd` (`ppoll`) and gives back `Interrupted` when `interrupt::came()`; the prims (`intr!` in io.rs) serve the handlers by `check_ints_at` and read again (the IO is read from the arguments again: a handler allocates).  `__io_ready` (select, wait_*, the `*_nonblock` probes), `flock` (try in 1 ms slices), `system` and the close of a `popen` (`try_wait` in 1 ms slices; a handler that raises leaves the child to `Vm::children`) the same.  `IO.select` polls in 5 ms slices with `sleep`.  A partial `read(n)` keeps what it has in the read buffer when a handler raises.
* `$?` of a `popen` child is set at `close` only if `Process::Status` is loaded (it is after the first backtick or `system`).
