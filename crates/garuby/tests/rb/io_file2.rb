require "tmpdir"
D = "#{Dir.tmpdir}/garuby-io2-#{Process.pid}"
Dir.mkdir(D)
def t(n)
  r = yield
  puts "#{n}: #{r.inspect.gsub(D, "D")}"
rescue Exception => e
  puts "#{n}: #{e.class}: #{e.message.lines.first.to_s.strip.gsub(D, "D")[0, 140]}"
end
P = "#{D}/a.txt"
File.write(P, "alpha\nbeta\n\n\ngamma\ndelta")
t("gets") { File.open(P) { |f| [f.gets, f.gets("a"), f.gets(2), f.gets(nil), f.gets, f.lineno, $.] } }
t("gets chomp") { File.open(P) { |f| [f.gets(chomp: true), f.gets("", chomp: true), f.gets("")] } }
t("paragraph") { File.open(P) { |f| a = []; while (l = f.gets("")); a << l; end; a } }
t("each_line args") { File.open(P) { |f| [f.each_line("a").to_a, f.rewind, f.each_line(3).first(3), f.each_line(chomp: true).to_a] } }
t("readlines") { [File.readlines(P, "a"), File.readlines(P, 4).size, File.readlines(P, nil), File.readlines(P, "", chomp: true)] }
t("foreach") { r = []; File.foreach(P) { |l| r << l.size }; [r, File.foreach(P).to_a.size, File.foreach(P, chomp: true).first] }
t("getc") { File.open(P) { |f| [f.getc, f.getbyte, f.readchar, f.readbyte, f.ungetc("Z"), f.getc, f.ungetbyte(65), f.read(2), f.each_char.first(2), f.each_byte.first(2)] } }
t("pos") { File.open(P) { |f| f.read(3); a = [f.pos, f.tell]; f.pos = 1; b = f.getc; f.seek(2, :CUR); c = f.getc; f.seek(-1, IO::SEEK_END); [a, b, c, f.read, f.eof?, f.rewind, f.lineno] } }
t("modes") { File.open(P) { |f| f.write("x") } }
t("modes2") { File.open(P, "w") { |f| f.read } }
t("modes3") { File.open(P, "r+") { |f| f.write("ALPHA"); f.rewind; f.read(7) } }
t("w+") { File.open(P, "w+") { |f| f.write("hello"); f.rewind; f.read } }
t("a+") { File.open(P, "a+") { |f| f.write("!!"); f.rewind; f.read } }
t("excl") { File.open(P, "wx") { } }
t("bad mode") { File.open(P, "z") }
t("integer mode") { File.open(P, File::WRONLY | File::APPEND) { |f| f.write("?"); f.pos } ; File.read(P) }
t("closed ops") { f = File.open(P); f.close; [f.closed?, (f.close), (f.gets rescue $!.message), (f.eof? rescue $!.message), (f.pos rescue $!.message), (f.write("x") rescue $!.message)] }
t("inspect") { f = File.open(P); a = f.inspect; f.close; [a, f.inspect, STDOUT.inspect, STDERR.inspect, STDIN.inspect] }
t("fileno") { [STDIN.fileno, STDOUT.fileno, STDERR.fileno, $stdin.fileno, $stderr.sync, $stdout.sync, STDOUT.tty?.class] }
t("size etc") { File.write(P, "12345"); f = File.open(P); a = [f.size, File.size(P), File.size?(P), File.zero?(P), File.empty?(P), f.stat.size, f.stat.file?, File.stat(P).ftype, File.ftype(D), f.mtime.class, f.stat.mtime.class, File.mtime(P) <= Time.now]; f.close; a }
t("truncate") { File.open(P, "r+") { |f| f.truncate(2) }; [File.read(P), File.truncate(P, 1), File.read(P)] }
t("rename etc") { File.rename(P, "#{D}/b"); File.symlink("#{D}/b", "#{D}/l"); [File.exist?(P), File.symlink?("#{D}/l"), File.readlink("#{D}/l") == "#{D}/b", File.lstat("#{D}/l").symlink?, File.realpath("#{D}/l") == File.realpath("#{D}/b"), File.identical?("#{D}/l", "#{D}/b"), File.link("#{D}/b", "#{D}/h"), File.stat("#{D}/h").nlink, File.chmod(0600, "#{D}/b"), File.stat("#{D}/b").mode.to_s(8), File.world_readable?("#{D}/b")] }
t("rename err") { File.rename("#{D}/nope", "#{D}/x") }
t("readlink err") { File.readlink("#{D}/b") }
t("access") { [File.readable?("#{D}/b"), File.writable?("#{D}/b"), File.executable?("#{D}/b"), File.executable?(D), File.owned?("#{D}/b")] }
t("utime") { File.utime(Time.at(1000), Time.at(2000), "#{D}/b"); [File.atime("#{D}/b").to_i, File.mtime("#{D}/b").to_i] }
t("pipe") { r, w = IO.pipe; w.puts "hi"; w.write("a", "b"); w.close; [r.gets, r.read, r.eof?, r.read, r.read(1)] }
t("pipe block") { IO.pipe { |r, w| w << "z"; w.close; r.read } }
t("pipe err") { r, w = IO.pipe; w.close; [(r.write("x") rescue $!.class), (w.read rescue $!.class), (r.readpartial(1) rescue $!.class)] }
t("popen r+") { IO.popen("cat", "r+") { |io| io.write("abc"); io.close_write; io.read } }
t("popen w") { IO.popen(["cat"], "w") { |io| io.write("") }.class }
t("popen sh") { IO.popen("echo $((1+2))") { |io| io.read } }
t("popen enoent") { IO.popen(["nonexistent-cmd-zz"]) { } }
t("popen env") { IO.popen({"ZZ" => "1"}, ["sh", "-c", "echo $ZZ"]) { |i| i.read } }
t("popen pid") { io = IO.popen(["true"]); pid = io.pid.class; io.close; [pid, $?.class, $?.success?] }
t("system") { [system("true"), system("exit 3"), $?.exitstatus, system("nonexistent-cmd-zz"), system("echo", "sys")] }
t("read forms") { File.write("#{D}/c", "0123456789"); [IO.read("#{D}/c", 3), IO.read("#{D}/c", 3, 2), IO.read("#{D}/c", nil, 8), File.read("#{D}/c", 0), IO.binread("#{D}/c", 2, 1), (IO.read("#{D}/c", -1) rescue $!.message), File.new("#{D}/c").read(0)] }
t("write forms") { [IO.write("#{D}/c", "ab"), IO.write("#{D}/c", "X", 1), File.read("#{D}/c"), IO.write("#{D}/c", "yy", mode: "a"), File.read("#{D}/c"), IO.binwrite("#{D}/d", "bin"), File.write("#{D}/d", 12)] }
t("copy_stream") { File.write("#{D}/c", "0123456789"); [IO.copy_stream("#{D}/c", "#{D}/e"), File.read("#{D}/e"), IO.copy_stream("#{D}/c", "#{D}/e", 3, 2), File.read("#{D}/e")] }
t("readpartial") { File.open("#{D}/c") { |f| [f.readpartial(4), f.sysread(2), f.read_nonblock(100), (f.readpartial(1) rescue $!.class), f.read_nonblock(1, exception: false)] } }
t("binmode") { File.open("#{D}/c") { |f| [f.binmode?, f.binmode.equal?(f), f.binmode?, f.external_encoding.to_s] } }
t("enc") { File.open("#{D}/c", "r:iso-8859-1") { |f| f.external_encoding.to_s } }
t("w enc") { File.open("#{D}/c", "w") { |f| [f.external_encoding, f.internal_encoding] } }
t("open perm") { File.open("#{D}/p", "w", 0600) { }; File.stat("#{D}/p").mode.to_s(8) }
t("File.new kw") { File.new("#{D}/p", mode: "r").class }
t("open ret") { [File.open("#{D}/p") { 42 }, File.open("#{D}/p", &:size)] }
t("open dir") { File.open(D).read }
t("write to dir") { File.open(D, "w") }
t("puts/print") { File.open("#{D}/o", "w") { |f| f.puts "a", ["b", ["c"]], nil, 1; f.print "x", "y"; f << 1 << :z; f.printf("%03d", 5); f.putc "Q"; f.putc 65 }; File.read("#{D}/o") }
t("tty") { File.open(P) { |f| f.isatty } }
t("sync") { File.open(P) { |f| [f.sync, f.sync = true, f.sync, f.fsync, f.fdatasync, f.flush.class] } }
t("flock") { File.open(P) { |f| [f.flock(File::LOCK_EX), f.flock(File::LOCK_NB | File::LOCK_SH), f.flock(File::LOCK_UN)] } }
t("to_io etc") { File.open(P) { |f| [f.to_io.equal?(f), f.path == P, f.to_path == P, IO.try_convert(f).equal?(f), IO.try_convert("x"), f.autoclose?] } }
t("IO.new") { f = File.open(P); g = IO.new(f.fileno, "r", autoclose: false); a = [g.fileno == f.fileno, g.autoclose?, g.read.size]; g.close; f.close; a }
t("IO.new bad") { IO.new(9999) }
t("sysopen") { fd = IO.sysopen(P); f = IO.new(fd); r = f.read; f.close; r }
t("allocate") { IO.allocate.read }
t("Errno") { [Errno::EPIPE::Errno, Errno::ENOTEMPTY.new.message, Errno::EXDEV::Errno, Errno::EWOULDBLOCK, Errno::ECONNRESET.superclass, SystemCallError.new(32).class, Errno::ELOOP::Errno] }
t("IO consts") { [IO::SEEK_CUR, IO::SEEK_SET, File::RDWR, IO::EWOULDBLOCKWaitReadable.ancestors.include?(IO::WaitReadable), IO::EAGAINWaitReadable.superclass] }
t("Kernel open") { open(P) { |f| f.read } }
t("Kernel gets") { $stdin.class }
t("each_line enum") { File.open(P) { |f| e = f.each_line; [e.class, e.next] } }
t("lineno=") { File.open(P) { |f| f.lineno = 10; f.gets; [f.lineno, $.] } }
t("ungetc multi") { File.open(P) { |f| f.ungetc("xyz"); [f.read(4), f.pos] } }
t("eof unreadable") { File.open("#{D}/o", "w") { |f| f.eof? } }
t("sysseek") { File.open(P) { |f| f.sysseek(2) } }
t("pread") { File.open(P) { |f| [f.pread(2, 1), f.pos] } }
t("to_s") { File.open(P) { |f| f.to_s =~ /\A#<File:0x[0-9a-f]+>\z/ ? :ok : f.to_s } }
t("File.exist") { [File.exist?(P), File.exist?("#{D}/zz"), File.file?(P), File.directory?(D), File.directory?(P), FileTest.file?(P), FileTest.size?(P), FileTest.readable?(P)] }
t("split etc") { [File.split("/a/b/c.rb"), File.split("c"), File.split("/"), File.basename("/a/b.rb", ".rb"), File.extname("x.tar.gz")] }
t("realpath err") { File.realpath("#{D}/zz") }
t("realdirpath") { File.realdirpath("#{D}/zz") == File.join(File.realpath(D), "zz") }
t("expand") { File.expand_path("x", "/a/b") }
t("fnmatch") { [File.fnmatch("*.rb", "a.rb"), File.fnmatch("*.rb", ".a.rb"), File.fnmatch("*.rb", ".a.rb", File::FNM_DOTMATCH), File.fnmatch("*", "a/b"), File.fnmatch("*", "a/b", File::FNM_PATHNAME), File.fnmatch("**/*.rb", "a/b/c.rb", File::FNM_PATHNAME), File.fnmatch("**/*.rb", "c.rb", File::FNM_PATHNAME), File.fnmatch("a?c", "abc"), File.fnmatch("[a-c]x", "bx"), File.fnmatch("[!a-c]x", "bx"), File.fnmatch("{a,b}", "a"), File.fnmatch("{a,b}", "a", File::FNM_EXTGLOB), File.fnmatch("A", "a", File::FNM_CASEFOLD), File.fnmatch('\*', "*"), File.fnmatch('\*', '\*', File::FNM_NOESCAPE), File.fnmatch?("*/b", "a/b"), File.fnmatch("a*", "a"), File.fnmatch("", "")] }
Dir.mkdir("#{D}/g"); Dir.mkdir("#{D}/g/.hid"); Dir.mkdir("#{D}/g/x"); Dir.mkdir("#{D}/g/x/y")
%w[g/a.rb g/B.rb g/.dot.rb g/x/c.rb g/x/y/d.rb g/.hid/e.rb g/x.txt].each { |f| File.write("#{D}/#{f}", "") }
File.symlink("#{D}/g/x", "#{D}/g/lnk")
Dir.chdir(D) do
t("glob1") { [Dir.glob("g/*"), Dir.glob("g/*.rb"), Dir.glob("g/**/*.rb"), Dir.glob("g/**/"), Dir.glob("g/*/"), Dir.glob("g/**"), Dir.glob("g/*", File::FNM_DOTMATCH), Dir.glob("g/**/*.rb", File::FNM_DOTMATCH)] }
t("glob2") { [Dir.glob("g/?.rb"), Dir.glob("g/[a-b].rb"), Dir.glob("g/{a,B}.rb"), Dir.glob("g/x/{y,}"), Dir.glob("g/{x,x/y}/*.rb"), Dir.glob("*/x*"), Dir.glob("g/X/", File::FNM_CASEFOLD), Dir.glob("g/lnk/*"), Dir.glob("g/**/c.rb"), Dir.glob("**/d.rb")] }
t("glob3") { [Dir.glob("*.rb", base: "g"), Dir.glob("**/*.rb", base: "g"), Dir.glob("x/*", base: "g"), Dir.glob("*", base: "g/x"), Dir.glob("nope/*", base: "g"), Dir.glob(["g/*.rb", "g/*.txt"]), Dir["g/*.txt", "g/a.rb"], Dir.glob("g/a.rb") { |x| x }, Dir.glob("g/zz")] }
t("glob4") { [Dir.glob("/tmp/../tmp/."), Dir.glob("./g/a.rb"), Dir.glob("g//a.rb"), Dir.glob(""), Dir.glob("g/"), Dir.glob("g/a.rb/"), Dir.glob("g/*.RB"), Dir.glob("g/\\a.rb")] }
t("Dir ops") { d = Dir.new("g"); a = [d.path, d.read.class, d.children.sort, d.each_child.to_a.sort, d.each.to_a.sort, d.tell.class, d.rewind.equal?(d), d.close, (d.read rescue $!.class), d.inspect]; a }
t("Dir misc") { [Dir.entries("g").sort, Dir.children("g").sort, Dir.exist?("g"), Dir.empty?("g"), Dir.empty?("g/x/y"), (Dir.new("nope") rescue $!.class), Dir.home.class, Dir.pwd == D || File.realpath(Dir.pwd) == File.realpath(D)] }
end
t("Dir.open block") { Dir.open("#{D}/g") { |d| d.class } }
t("Dir.each_child") { Dir.each_child("#{D}/g").to_a.size }
t("Dir.unlink") { Dir.mkdir("#{D}/zz"); [Dir.unlink("#{D}/zz"), Dir.exist?("#{D}/zz")] }
system("rm", "-r", D)
