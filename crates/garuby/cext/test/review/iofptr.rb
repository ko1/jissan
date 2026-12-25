# What an extension writes in an rb_io_t is the IO's, also when it is left by an exception; what Ruby does to the IO is seen in it.
$LOAD_PATH.unshift ARGV[0]; require "iofptr"; F = Fptr
def t(l) = ($stdout.write("#{l}: #{(begin; yield.inspect; rescue Exception => e; "raised #{e.class}: #{e.message}"; end).gsub(/0x\h+/, "0x").gsub(/fd \d+/, "fd N")}\n"); $stdout.flush)
RW = 3; SYNC = 8; NOLOOK = 0x100
# (a descriptor of its own, for reading and writing)
def fd = IO.sysopen("/tmp/garuby-iofptr-#{Process.pid}", IO::RDWR | IO::CREAT | IO::TRUNC)
at_exit { File.unlink("/tmp/garuby-iofptr-#{Process.pid}") }
def open?(n) = File.exist?("/proc/self/fd/#{n}")

t("init") { io = F.init(IO.allocate, fd, 0); [F.mode(io), io.sync, io.binmode?, io.external_encoding, io.write("ab"), io.rewind, io.read, io.closed?, io.close] }
t("init, raise") { io = IO.allocate; n = fd; e = (F.init(io, n, 1) rescue $!.class); [e, io.closed?, io.fileno == n, io.write("x"), io.close, open?(n)] }
t("init, throw") { io = IO.allocate; n = fd; r = catch(:out) { F.init(io, n, 2) }; r2 = (catch(:x) { F.init(IO.allocate, fd, 2) } rescue $!.class); [r, r2, (io.fileno == n rescue $!.message)] }
t("init in a block") { F.init(IO.allocate, fd, 3) { |io| [F.mode(io), io.write("q"), io.sync] } }
t("init, closed in a block") { io = nil; [F.init(IO.allocate, fd, 3) { |x| io = x; x.close; x.closed? }, io.closed?] }
t("init twice") { io = IO.allocate; a = fd; F.init(io, a, 0); b = fd; F.init(io, b, 0); [io.fileno == b, open?(a), io.close, open?(b)] }
t("init of a closed one") { io = IO.allocate; F.init(io, fd, 0); io.close; F.init(io, fd, 0); [io.closed?, io.write("a"), io.close] }
t("init of no IO") { F.init("x", 1, 0) }
t("null") { [F.null?(IO.allocate), F.null?($stdout), F.null?(File.open("/dev/null").tap(&:close))] }
t("uninitialized") { F.mode(IO.allocate) }
t("closed") { F.mode(File.open("/dev/null").tap(&:close)) }
t("frozen") { F.mode(File.open("/dev/null").freeze) }

def io = F.init(IO.allocate, fd, 0)
t("set_mode") { i = io; F.set_mode(i, 0, 1, false); [F.mode(i), (i.read rescue $!.message), i.write("a"), F.set_mode(i, 1, 2, false), i.rewind, i.read, (i.write("b") rescue $!.message)] }
t("set_mode, raise") { i = io; e = (F.set_mode(i, 0, 2 | SYNC, true) rescue $!.class); [e, F.mode(i), i.sync, (i.write("b") rescue $!.message)] }
t("dup has the bits") { i = io; d = i.dup; F.set_mode(i, 0, NOLOOK, false); [F.mode(i), F.mode(d)] }
t("around nothing") { i = io; F.set_mode(i, 0, NOLOOK, false); F.around(i) { |x| F.mode(x) } }
t("around close") { i = io; F.around(i) { |x| x.close; x.closed? } }
t("around sync") { i = io; [F.around(i) { |x| x.sync = false }, i.sync] }
t("around set") { i = io; [F.around(i) { |x| F.set_mode(x, 0, NOLOOK, false) }, F.mode(i)] }
t("around in around") { i = io; [F.around(i) { |x| F.around(x) { |y| F.set_mode(y, 0, SYNC, false); y.sync } }, i.sync] }
t("around raise") { i = io; F.set_mode(i, 0, NOLOOK, false); e = (F.around(i) { raise "x" } rescue $!.message); [e, F.mode(i)] }
t("around break") { i = io; F.set_mode(i, 0, NOLOOK, false); [F.around(i) { break 5 }, F.mode(i)] }
t("around reopen") { i = File.open("/dev/null"); r = F.around(i) { |x| x.reopen("/dev/zero"); x.read(1) }; [r, i.path] }
t("around reopen io") { i = File.open("/dev/null"); r = F.around(i) { |x| File.open("/dev/zero") { |z| x.reopen(z) }; x.read(1) }; r }
t("around init") { i = io; r = F.around(i) { |x| x.close; 1 }; [r, (F.around(i) { 1 } rescue $!.message)] }
t("check closed") { i = io; F.check(i) { |x| x.close } }
t("check open") { i = io; F.check(i) { |x| x.write("z") } }
t("two fibers") do
  i = io
  F.set_mode(i, 0, NOLOOK | SYNC, false)
  a = Fiber.new { F.around(i) { Fiber.yield 1; F.set_mode(i, SYNC, 0, false); Fiber.yield 2; F.mode(i) } }
  b = Fiber.new { F.around(i) { Fiber.yield 3; m = F.mode(i); F.set_mode(i, 0, 1, false); Fiber.yield m; F.mode(i) } }
  [a.resume, b.resume, F.mode(i), a.resume, b.resume, F.mode(i), a.resume, b.resume, F.mode(i)]
end
t("fiber closes") { i = io; a = Fiber.new { F.around(i) { Fiber.yield } }; a.resume; Fiber.new { i.close }.resume; a.resume }
t("fiber left") { i = io; F.set_mode(i, 0, NOLOOK, false); 20.times { f = Fiber.new { F.around(i) { Fiber.yield } }; f.resume }; GC.start; [F.mode(i), i.write("l")] }
t("path") { i = io; [F.get_path(i), i.path, F.set_path(i, "a/b"), i.path, F.get_path(i), F.get_path(File.open("/dev/null"))] }
t("two at once") { a = io; b = io; F.set_mode(b, 0, NOLOOK, false); [F.around(a) { F.around(b) { F.set_mode(a, 0, SYNC, false) } }, a.sync, b.sync, F.mode(a), F.mode(b)] }
t("gc") { 2000.times { F.init(IO.allocate, fd, 0) }; GC.start; Dir.children("/proc/self/fd").size < 1500 }
t("gc, raise") { 2000.times { F.init(IO.allocate, fd, 1) rescue 0 }; GC.start; Dir.children("/proc/self/fd").size < 1500 }

[Array, String, Object].each do |k|
  t("frozen #{k}") do
    i = io
    # (`sync`, not F.mode: that hands on what C wrote itself)
    o = Class.new(k) { define_method(:inspect) { m = i.sync; i.close; "sync #{m}" } }.new.freeze
    r = F.frozen(i, o)
    [r[0], r[1][/sync \w+/], r[2], i.closed?]
  end
end
t("read ahead") do
  r, w = IO.pipe
  w.write("line\nabcdefgh")
  w.close
  [F.ahead(r) { 1 }, F.ahead(r) { r.gets }, F.ahead(r) { r.getc }, F.ahead(r) { r.getc; raise "a" + "message" }, F.ahead(r) { raise "same" * 2 }, r.read(1), F.ahead(r) { r.read }, r.read]
end

r, w = IO.pipe
rn, wn = r.fileno, w.fileno
name = ->(a) { a.map { |x| x == "r#{rn}" ? :r : x == "w#{wn}" ? :w : x == "w#{rn}" ? :wr : x } }
t("wait") { [F.wait1(rn, 1, 0.01), F.wait1(wn, 4, nil), F.wait1(999, 1, nil), F.wait1(rn, 5, 0)] }
t("select") { [name.(F.sel([rn], [], 0.01)), name.(F.sel([rn], [wn], nil)), name.(F.sel([999], [], 1)), name.(F.sel([], [], 0.01))] }
w.write("x")
t("readable") { [F.wait1(rn, 1, nil), name.(F.sel([rn], [wn], nil)), F.maybe(Errno::EAGAIN::Errno, r, nil), F.maybe(Errno::EINTR::Errno, r, nil), F.maybe(Errno::EPIPE::Errno, r, nil)] }
r.read(1)
t("timed out") { F.maybe(Errno::EAGAIN::Errno, r, 0.01) }
w.close
t("hang up") { [F.wait1(rn, 1, nil), name.(F.sel([rn], [], nil))] }
t("fdopen") { a = F.fdopen(fd, IO::RDWR, nil); b = F.fdopen(fd, IO::RDONLY, "/x"); c = F.fdopen(fd, IO::WRONLY, nil); [a.class, a.write("a"), b.class, b.path, (b.write("a") rescue $!.message), (c.read rescue $!.message)] }
t("fdopen bad") { F.fdopen(999, 0, nil) }
[[false, "EAGAIN"], [true, "EAGAIN"], [true, "EINPROGRESS"], [false, "ECONNABORTED"], [true, "EPIPE"]].each { |k, e| t("fail #{k} #{e}") { begin; F.fail(k, Errno.const_get(e)::Errno, "m"); rescue SystemCallError; [$!.class, $!.message, IO::WaitReadable === $!, IO::WaitWritable === $!]; end } }
t("fail nil") { F.fail(true, Errno::EAGAIN::Errno, nil) }
t("region") { F.region(r) }
t("gc_for_fd") { [F.gcfd(Errno::EMFILE::Errno), F.gcfd(Errno::EAGAIN::Errno)] }
$stdout.flush
