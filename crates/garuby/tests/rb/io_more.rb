# io_more: IO, File and Dir against CRuby: the cases of the review of rails-1d (2026-12-24), each in a directory of its own.
require "tmpdir"
$VERBOSE = nil
TOP = Dir.mktmpdir("garuby-io_more")
at_exit { Dir.chdir("/"); require "fileutils"; FileUtils.rm_rf(TOP) }

puts "-- dup_position"
Dir.mkdir("#{TOP}/0")
Dir.chdir("#{TOP}/0")
File.write("a","A\nB\nC\n")
f = File.open("a"); p f.gets; g = f.dup; p g.gets, g.pos, g.lineno, g.path, f.gets
g.close; p f.closed?, f.gets

puts "-- clone_position"
Dir.mkdir("#{TOP}/1")
Dir.chdir("#{TOP}/1")
File.write("a","A\nB\nC\n")
f = File.open("a"); p f.gets; g = f.clone; p g.gets

puts "-- dup_append"
Dir.mkdir("#{TOP}/2")
Dir.chdir("#{TOP}/2")
File.write("a","xx")
f = File.open("a","a+"); g = f.dup; g.write "yy"; f.write "zz"; g.close; f.close; p File.read("a")

puts "-- close_in_block"
Dir.mkdir("#{TOP}/3")
Dir.chdir("#{TOP}/3")
File.write("a","A\n")
p File.open("a") { |f| f.close; 3 }
p File.open("a") { |f| f.read }
p((File.open("a") { |f| $f = f; raise "x" } rescue $!.message), $f.closed?)
p [1].each { File.open("a") { |f| $f = f; break 7 } }, $f.closed?
p catch(:q) { File.open("a") { |f| $f = f; throw :q, 8 } }, $f.closed?
p $f.close, $f.close

puts "-- ops_after_close"
Dir.mkdir("#{TOP}/4")
Dir.chdir("#{TOP}/4")
def t; r = yield; p r; rescue Exception => e; puts "#{e.class}: #{e.message}"; end
File.write("a","A\n")
f = File.open("a","r+"); f.close
%i[read gets getc getbyte readline eof? pos rewind fileno sync flush fsync stat lineno tty? pid binmode external_encoding autoclose? close_on_exec? to_io path inspect closed? close size close_read close_write readlines each_line each_byte each_char mtime].each { |m| print m, " "; t { m.to_s.start_with?("each") ? f.__send__(m) {} : f.__send__(m) } }
t { f.write "a" }; t { f.puts }; t { f.print "a" }; t { f << 1 }; t { f.seek 0 }; t { f.pos = 0 }; t { f.write } ; t { f.truncate 0 }; t { f.flock File::LOCK_SH }; t { f.sync = true }; t { f.lineno = 3 }; t { f.ungetc "a" }; t { f.dup }

puts "-- wrong_direction"
Dir.mkdir("#{TOP}/5")
Dir.chdir("#{TOP}/5")
def t; r = yield; p r; rescue Exception => e; puts "#{e.class}: #{e.message}"; end
File.write("a","A\n")
f = File.open("a"); t { f.write "x" }; t { f.puts }; t { f.write }; t { f.truncate(0) }; t { f.close_write }; t { f.close_read }; p f.closed?
f = File.open("a","a"); t { f.read }; t { f.gets }; t { f.eof? }; t { f.getc }; t { f.read(0) }; t { f.close_read }; t { f.close_write }; p f.closed?
p File.read("a")

puts "-- reopen_path"
Dir.mkdir("#{TOP}/6")
Dir.chdir("#{TOP}/6")
File.write("a","A\nB\n"); File.write("b","1\n2\n")
f = File.open("a"); f.gets; p f.lineno; fd = f.fileno
f.reopen("b"); p f.gets, f.lineno, f.fileno == fd, f.path
f.reopen("a","w"); f.write "zz"; f.close; p File.read("a")

puts "-- reopen_missing"
Dir.mkdir("#{TOP}/7")
Dir.chdir("#{TOP}/7")
def t; r = yield; p r; rescue Exception => e; puts "#{e.class}: #{e.message}"; end
File.write("a","A\nB\n")
f = File.open("a"); t { f.reopen("nope") }; p f.closed?; t { f.gets }

puts "-- reopen_io"
Dir.mkdir("#{TOP}/8")
Dir.chdir("#{TOP}/8")
def t; r = yield; p r.class; rescue Exception => e; puts "#{e.class}: #{e.message}"; end
File.write("a","A\nB\n"); File.write("b","1\n2\n")
f = File.open("a"); g = File.open("b"); t { f.reopen(g) }; p f.gets

puts "-- autoclose_false"
Dir.mkdir("#{TOP}/9")
Dir.chdir("#{TOP}/9")
File.write("a","A\nB\n")
fd = IO.sysopen("a"); f = IO.new(fd, autoclose: false); p f.gets; p f.autoclose?; f.close; g = (IO.new(fd) rescue p($!.class)); p g.class

puts "-- copy_stream_header"
Dir.mkdir("#{TOP}/10")
Dir.chdir("#{TOP}/10")
# header, then IO.copy_stream(File, File): the destination is an open File
File.write("src", "body")
out = File.open("out", "wb"); out.write "HEADER"; src = File.open("src"); p IO.copy_stream(src, out), out.pos; out.close; p File.read("out")

puts "-- neg_limit_loop"
Dir.mkdir("#{TOP}/11")
Dir.chdir("#{TOP}/11")
File.write("a","ab\ncd\n")
f = File.open("a"); f.getc; n = 0; f.each_line(-1) { |l| p l; break if (n += 1) > 3 }

puts "-- exist_then_removed"
Dir.mkdir("#{TOP}/12")
Dir.chdir("#{TOP}/12")
p File.exist?("a")

puts "-- popen_deadlock_two"
Dir.mkdir("#{TOP}/13")
Dir.chdir("#{TOP}/13")
# a second child must not keep the write end of the first one's stdin
a = IO.popen("cat", "r+"); b = IO.popen("sleep 3"); t = Time.now; a.puts "x"; a.close_write; p a.read, Time.now - t < 2

puts "-- filetest"
Dir.mkdir("#{TOP}/14")
Dir.chdir("#{TOP}/14")
File.write("a","x"); p FileTest.exist?("a"), FileTest.size?("a"), FileTest.zero?("a"), (FileTest.foo rescue $!.class), File.const_get(:Stat), File::Stat.instance_method(:size).class

puts "-- include_enum"
Dir.mkdir("#{TOP}/15")
Dir.chdir("#{TOP}/15")
File.write("a","3\n1\n2\n"); File.open("a") { |f| p f.sort, f.lineno; f.rewind; p f.map(&:to_i), f.each_with_index.to_a; f.rewind; p f.first(2), f.gets, f.include?("x"), f.min }

puts "-- each_enum"
Dir.mkdir("#{TOP}/16")
Dir.chdir("#{TOP}/16")
File.write("a","3\n1\n2\n"); f = File.open("a"); e = f.each_line; p e.next, f.gets, e.next, (e.next rescue $!.class); p File.foreach("a").with_index.map { |l, i| [i, l] }, File.foreach("a").size, File.foreach("a", chomp: true).next, File.foreach("a").inspect, f.each_line(chomp: true).inspect, f.each_byte.inspect

puts "-- select_waits"
Dir.mkdir("#{TOP}/17")
Dir.chdir("#{TOP}/17")
r, w = IO.pipe; t = Time.now; IO.select([r], nil, nil, 0.2); d = Time.now - t; p d >= 0.2, d < 0.6

puts "-- pipe_wait"
Dir.mkdir("#{TOP}/18")
Dir.chdir("#{TOP}/18")
r, w = IO.pipe; t = Time.now; r.wait(0.2); p Time.now - t >= 0.2

puts "-- nonblock_first"
Dir.mkdir("#{TOP}/19")
Dir.chdir("#{TOP}/19")
r, w = IO.pipe; w.write_nonblock("a" * 10_000); p r.read_nonblock(4)

puts "-- close_read_popen"
Dir.mkdir("#{TOP}/20")
Dir.chdir("#{TOP}/20")
f = IO.popen("cat > o", "r+"); f.close_read; f.write "abc"; f.close; sleep 0.05; p File.read("o")

puts "-- utime_fifo"
Dir.mkdir("#{TOP}/21")
Dir.chdir("#{TOP}/21")
File.mkfifo("ff"); p File.utime(9,9,"ff"), File.mtime("ff").to_i

puts "-- lutime"
Dir.mkdir("#{TOP}/22")
Dir.chdir("#{TOP}/22")
File.write("a",""); File.symlink("a","l"); File.utime(5,5,"a"); File.lutime(77, 77, "l"); p File.lstat("l").mtime.to_i, File.mtime("a").to_i

puts "-- dir_glob_utf"
Dir.mkdir("#{TOP}/23")
Dir.chdir("#{TOP}/23")
%w[あ.rb い.rb ab.rb].each { |x| File.write(x,"") }; p Dir.glob("?.rb"), Dir.glob("[あ-う].rb"), Dir.glob("??.rb"), Dir.glob("[!a]*")

puts "-- glob_symlink_loop"
Dir.mkdir("#{TOP}/24")
Dir.chdir("#{TOP}/24")
Dir.mkdir("d"); File.symlink("../d", "d/self"); File.write("d/f",""); p Dir.glob("**/*"), Dir.glob("**/f"), Dir.glob("d/*/f"), Dir.glob("d/self/**/*")

puts "-- stat2"
Dir.mkdir("#{TOP}/25")
Dir.chdir("#{TOP}/25")
File.write("a","xyz"); Dir.mkdir("d"); File.symlink("a","l"); File.link("a","h")
p File.identical?("a","h"), File.identical?("a","l"), File.identical?("a","d"), File.identical?("a","nope")
f = File.open("a"); p((File.exist?(f) rescue $!.class), (File.size(f) rescue $!.class), (File.file?(f) rescue $!.class), (File.identical?(f, "a") rescue $!.class), (File.zero?(f) rescue $!.class))
r, w = IO.pipe; p((File.exist?(r) rescue $!.class), (File.pipe?(r) rescue $!.class), (File.file?(r) rescue $!.class))
[nil, 3, :a].each { |x| %i[exist? file? size stat basename dirname extname join].each { |m| p((File.__send__(m, x) rescue [m, x, $!.class, $!.message])) } }
p File::Stat.new("a").inspect.gsub(/=[^,]*/,"")

puts "-- utime2"
Dir.mkdir("#{TOP}/26")
Dir.chdir("#{TOP}/26")
File.write("a","x"); File.write("b", ""); File.chmod(0200, "b"); p((File.utime(5, 5, "b") rescue $!.class)); p File.mtime("b").to_i; Dir.mkdir("d"); p File.utime(9,9,"d"), File.mtime("d").to_i; t = Time.at(1000000000, 123456789, :nsec); File.utime(t, t, "a"); p File.mtime("a") == t, File.mtime("a").nsec

puts "-- file_copy_mtime"
Dir.mkdir("#{TOP}/27")
Dir.chdir("#{TOP}/27")
File.write("a","x"); File.utime(Time.at(1700000000, 987654321, :nsec), Time.at(1700000000, 987654321, :nsec), "a"); File.write("b",""); File.utime(File.atime("a"), File.mtime("a"), "b"); p File.mtime("a") == File.mtime("b")

puts "-- eof_truncate"
Dir.mkdir("#{TOP}/28")
Dir.chdir("#{TOP}/28")
File.write("a", "0123456789\n" * 10); f = File.open("a", "r+"); f.gets; f.truncate(11); p f.eof?, f.gets

puts "-- pread_keeps"
Dir.mkdir("#{TOP}/29")
Dir.chdir("#{TOP}/29")
File.write("a","0123456789"); f = File.open("a"); f.read(2); f.ungetc "Z"; f.pread(1, 0); p f.read(2)
File.write("e",""); g = File.open("e"); p((g.pread(1, 0) rescue $!.class)); w = File.open("a","r+"); w.pos = 4; (w.pread(5, 100) rescue 0); p w.pos; x = File.open("a","a"); (x.pread(1, 5) rescue 0)

puts "-- pwrite_append"
Dir.mkdir("#{TOP}/30")
Dir.chdir("#{TOP}/30")
File.write("a","0123456789"); File.open("a", "w") { |f| f.write "abcdef"; f.pwrite("ZZ", 1); f.write "g" }; p File.read("a")

puts "-- gets_nil_rs"
Dir.mkdir("#{TOP}/31")
Dir.chdir("#{TOP}/31")
File.write("a","1\n2\n"); $VERBOSE = nil; $/ = nil; p File.open("a", &:gets), File.readlines("a")

puts "-- bom"
Dir.mkdir("#{TOP}/32")
Dir.chdir("#{TOP}/32")
File.binwrite("a", "\xEF\xBB\xBFabc\n"); p File.open("a", "r:bom|utf-8", &:read), File.open("a", "r:BOM|UTF-8") { |f| f.gets; f.pos }; File.write("b", "é"); p File.open("b", "r:bom|utf-8", &:read); p File.read("a", encoding: "bom|utf-8").size, File.read("a", mode: "r:bom|utf-8").size

puts "-- dup_flags"
Dir.mkdir("#{TOP}/33")
Dir.chdir("#{TOP}/33")
f = File.open("a", "ab"); f.sync = true; g = f.dup; p g.sync, g.binmode?, g.path; g.close; p f.closed?; h = f.clone; p h.sync

puts "-- writev"
Dir.mkdir("#{TOP}/34")
Dir.chdir("#{TOP}/34")
r, w = IO.pipe; p w.write("a", :b, 3), w.write; w.close; p r.read

puts "-- system_env"
Dir.mkdir("#{TOP}/35")
Dir.chdir("#{TOP}/35")
p system({"FOO" => "bar", "HOME" => nil}, "echo $FOO:$HOME"); p system({"FOO" => 1}, "echo $FOO") rescue p $!.class; p system({3 => "x"}, "true") rescue p $!.class

