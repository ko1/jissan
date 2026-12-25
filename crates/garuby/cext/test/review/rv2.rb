$LOAD_PATH.unshift ARGV[0]; require "rv2"
ONLY = ENV["W"]
def t(l)
  return if ONLY && ONLY != l
  s = begin; yield.inspect; rescue Exception => e; "raised #{e.class}: #{e.message}"; end
  $stdout.write("#{l}: #{s.gsub(/0x\h+/, "0x")}\n"); $stdout.flush
end
F = "/tmp/rv2-#{Process.pid}"
def fd = IO.sysopen(F, IO::RDWR | IO::CREAT | IO::TRUNC)
at_exit { File.unlink(F) rescue 0 }
def nfd = Dir.children("/proc/self/fd").size
def open?(n) = File.exist?("/proc/self/fd/#{n}")
def pipe(s) = IO.pipe.then { |r, w| w.write(s); w.close; r }
def el; a = Process.clock_gettime(Process::CLOCK_MONOTONIC); r = yield; [r, (Process.clock_gettime(Process::CLOCK_MONOTONIC) - a).round(1)]; end

t("stale same length") { r = pipe("a\nbcdef"); r.gets; R.stale(r) { r.read(2); r.ungetbyte("XY") } }
t("stale same length, asked again") { r = pipe("a\nbcdef"); r.gets; R.stale2(r) { r.read(2); r.ungetbyte("XY") } }
t("stale reopen") { r = pipe("a\nbcdef"); r.gets; R.stale(r) { q = pipe("z\n12345"); q.gets; r.read(5); r.ungetbyte("12345") } }
t("ensure") { r = pipe("a\nbcdef"); r.gets; x = (R.ens(r) { raise "q" } rescue $!.message); [x, $seen] }
t("protect") { r = pipe("a\nbcdef"); r.gets; R.prot(r) { raise "q" } }
t("descriptor after fd=") { n = fd; [R.desc(IO.allocate, n) == n] }
t("pending after off") { r = pipe("a\nbcdef"); r.gets; R.pend(r) }
t("steal") { f = File.open("/dev/null"); n = R.steal(f); r = [f.closed?, f.close, (f.fileno rescue $!.message), open?(n)]; IO.for_fd(n).close; r }

r, w = IO.pipe
t("wait 0") { el { R.wait1(r.fileno, 1, [0, 0]) } }
t("wait huge ready") { el { R.wait1(w.fileno, 4, [1 << 62, 0]) } }
t("wait closed") { el { R.wait1(888, 1, [1, 0]) } }
t("wait -1") { el { R.wait1(-1, 1, [0, 100000]) } }
t("wait write end out") { R.wait1(w.fileno, 4, nil) }
t("wait write end in") { R.wait1(w.fileno, 1, [0, 10000]) }
t("sel null sets") { el { R.sel(0, nil, nil, nil, [0, 200000]) } }
t("sel empty sets") { el { R.sel(0, [], [], [], [0, 200000]) } }
t("sel null sets 0") { el { R.sel(0, nil, nil, nil, [0, 0]) } }
t("sel closed") { el { R.sel(889, [888], nil, nil, [1, 0]) } }
t("sel closed beyond max") { el { R.sel(r.fileno + 1, [888], nil, nil, [0, 1000]) } }
t("sel usec over") { el { R.sel(r.fileno + 1, [r.fileno], nil, nil, [0, 1_200_000]) } }
t("sel same in all") { R.sel(w.fileno + 1, [w.fileno], [w.fileno], [w.fileno], nil).tap { |a| a[2..].each { |x| x.map! { |y| y == w.fileno ? :w : y } } } }
hr, hw = IO.pipe
hw.close
t("hup out") { el { R.wait1(hr.fileno, 4, [0, 100000]) } }
t("hup pri") { el { R.wait1(hr.fileno, 2, [0, 100000]) } }
t("hup in") { el { R.wait1(hr.fileno, 1, [0, 100000]) } }
t("sel hup") { x = R.sel(hr.fileno + 1, [hr.fileno], [hr.fileno], [hr.fileno], [0, 100000]); [x[0], x[2].size, x[3].size, x[4].size] }
er, ew = IO.pipe
er.close
t("err in") { el { R.wait1(ew.fileno, 1, [0, 100000]) } }
t("err out") { el { R.wait1(ew.fileno, 4, [0, 100000]) } }
t("err pri") { el { R.wait1(ew.fileno, 2, [0, 100000]) } }
t("sel err") { x = R.sel(ew.fileno + 1, [ew.fileno], [ew.fileno], [ew.fileno], [0, 100000]); [x[0], x[2].size, x[3].size, x[4].size] }
t("big fd") do
  Process.setrlimit(:NOFILE, 4096)
  a, b = IO.pipe
  n = 3000
  keep = []
  (keep << File.open("/dev/null")) while keep.empty? || keep[-1].fileno < 1500
  x, y = IO.pipe
  y.write "a"
  s = R.sel(y.fileno + 1, [x.fileno], [y.fileno], nil, nil)
  q = [x.fileno > 1024, s[0], s[2] == [x.fileno], s[3] == [y.fileno], R.wait1(x.fileno, 1, nil)]
  keep.each(&:close)
  q
end

class NoAlloc < IO; class << self; undef_method :allocate; end; end
class BadInit < IO; def initialize(*) = raise("init was called"); end
class MyClose < IO; def close = ($stdout.print("[my close]"); super); def flush = ($stdout.print("[my flush]"); super); def wait(*) = raise("my wait"); def fileno = 77; def timeout = 0.01; def path = "mine"; end
RW = 3
t("opend") { n = fd; i = R.opend(IO, n, RW | 8, "pp", nil); [i.class, i.path, i.sync, i.inspect, i.fileno == n, i.autoclose?, i.binmode?, i.external_encoding, i.close, open?(n)] }
t("opend external") { n = fd; i = R.opend(File, n, 1 | 0x10000, nil, nil); [i.inspect.sub(/\d+/, "N"), i.autoclose?, i.close, open?(n)] }
t("opend bin") { i = R.opend(IO, fd, RW | 4, nil, nil); [i.binmode?, i.external_encoding] }
t("opend initialize") { i = R.opend(BadInit, fd, RW, nil, nil); i.class }
t("opend timeout") { i = R.opend(IO, fd, RW, nil, 1.5); i.timeout }
t("opend class bad") { b = nfd; 5.times { R.opend(Integer, fd, RW, nil, nil) rescue 0 }; nfd - b }
t("opend class bad e") { R.opend(Integer, fd, RW, nil, nil) }
t("opend path bad") { R.opend(IO, fd, RW, 12, nil) }
t("opend path mutable") { s = +"abc"; i = R.opend(IO, fd, RW, s, nil); s << "d"; [i.path, i.path.frozen?] }
t("fdo -") { i = R.fdo(fd, IO::RDWR, "-"); [i.class, i.path, i.inspect] }
t("fdo append") { i = R.fdo(fd, IO::RDWR | IO::APPEND, "x"); [i.class, i.path, R.rmode(i), i.sync, i.binmode?] }

require "pathname"
t("path s") { s = "abc"; R.getpath(s).equal?(s) }
t("path mutable") { s = +"abc"; z = R.getpath(s); [z.frozen?, z.equal?(s)] }
t("path pathname") { R.getpath(Pathname("x/y")) }
t("path nil") { R.getpath(nil) }
t("path int") { R.getpath(3) }
t("path to_str") { o = Object.new; def o.to_str = "q"; R.getpath(o) }
t("path to_path nil") { o = Object.new; def o.to_path = nil; R.getpath(o) }
t("path to_path int") { o = Object.new; def o.to_path = 1; R.getpath(o) }
t("path to_path private") { o = Object.new; def o.to_path = "zz"; o.singleton_class.send(:private, :to_path); R.getpath(o) }
t("path nul") { R.getpath("a\0b") }
t("path utf16") { R.getpath("ab".encode("UTF-16LE")) }
t("path sub") { c = Class.new(String); R.getpath(c.new("k")).class == c }

t("close override") { i = MyClose.for_fd(fd, "r+"); [R.closeit(i), i.closed?] }
t("wait override") { i = MyClose.for_fd(w.fileno, "w", autoclose: false); R.waitio(i, 4, nil) }
t("timeout override") { i = MyClose.for_fd(r.fileno, "r", autoclose: false); R.waitio(i, 1, 0.05) }
t("wait 0 timeout") { R.waitio(r, 1, 0) }
t("wait neg") { R.waitio(r, 1, -1) }
t("wait events 5") { R.waitio(w, 5, 0) }
t("wait hup out") { R.waitio(hr, 4, 0.1) }
t("wait err in") { R.waitio(ew, 1, 0.1) }
t("maybe closed") { R.maybe(Errno::EAGAIN::Errno, File.open("/dev/null").tap(&:close), nil) }
t("maybe uninit") { R.maybe(Errno::EAGAIN::Errno, IO.allocate, nil) }
t("setpath") { i = File.open("/dev/null"); s = +"new"; R.setpath(i, s); a = i.path; s << "er"; [a, i.path, i.inspect] }
puts "done"
