# io_buffer: IO, File and Dir against CRuby: the cases of the review of rails-1d (2026-12-24), each in a directory of its own.
require "tmpdir"
$VERBOSE = nil
TOP = Dir.mktmpdir("garuby-io_buffer")
at_exit { Dir.chdir("/"); require "fileutils"; FileUtils.rm_rf(TOP) }

puts "-- eof_then_append"
Dir.mkdir("#{TOP}/0")
Dir.chdir("#{TOP}/0")
File.write("a","A\n")
f = File.open("a"); p f.read, f.eof?; File.open("a","a") { |g| g.write "B\n" }; p f.eof?, f.gets, f.gets

puts "-- rplus_mix"
Dir.mkdir("#{TOP}/1")
Dir.chdir("#{TOP}/1")
File.write("a","0123456789\n")
f = File.open("a","r+"); p f.read(3); f.write "XY"; p f.pos, f.read(2); f.seek(-1, IO::SEEK_CUR); p f.getc; f.write "Z"; f.rewind; p f.read

puts "-- aplus_mix"
Dir.mkdir("#{TOP}/2")
Dir.chdir("#{TOP}/2")
File.write("a","012345\n")
f = File.open("a","a+"); p f.pos, f.read(2); f.write "XY"; p f.pos, f.read(2); f.seek 1; p f.getc; f.write "Q"; p f.pos; f.rewind; p f.read

puts "-- wplus_mix"
Dir.mkdir("#{TOP}/3")
Dir.chdir("#{TOP}/3")
f = File.open("a","w+"); f.write "hello\nworld\n"; p f.pos; f.rewind; p f.gets; f.write "W"; p f.pos; f.rewind; p f.readlines

puts "-- ungetc_write"
Dir.mkdir("#{TOP}/4")
Dir.chdir("#{TOP}/4")
File.write("a","0123456789")
f = File.open("a","r+"); f.read(3); f.ungetc("ab"); p f.pos; p f.read(4); f.ungetbyte(65); p f.getc, f.pos
f.ungetc "zz"; f.write "!"; f.rewind; p f.read

puts "-- ungetc_bof"
Dir.mkdir("#{TOP}/5")
Dir.chdir("#{TOP}/5")
File.write("a","0123")
f = File.open("a"); f.ungetc("xyz"); p((f.pos rescue $!.class)); p f.read

puts "-- unget_forms"
Dir.mkdir("#{TOP}/6")
Dir.chdir("#{TOP}/6")
def t; r = yield; p r; rescue Exception => e; puts "#{e.class}: #{e.message}"; end
File.write("a","0123")
f = File.open("a"); f.ungetc(0x3042); p f.getc; f.ungetc("あい"); p f.getc, f.getc; t { f.ungetc(nil) }; f.ungetbyte("AB"); p f.getc; f.ungetbyte(0x141); p f.getc; t { f.ungetc(:a) }; t { f.ungetbyte(:a) }
t { f.ungetbyte(nil) }; t { f.ungetc("") }; p f.read

puts "-- sysread_buffered"
Dir.mkdir("#{TOP}/7")
Dir.chdir("#{TOP}/7")
def t; r = yield; p r; rescue Exception => e; puts "#{e.class}: #{e.message}"; end
File.write("a","0123\n5678\n")
f = File.open("a","r+"); f.gets; t { f.sysread 2 }; t { f.sysseek 0 }; f.rewind; t { f.sysread 2 }; t { f.sysseek 4 }; t { f.sysread 3 }; t { f.sysread 100 }; t { f.sysread 1 }; t { f.sysread 0 }

puts "-- gets_forms"
Dir.mkdir("#{TOP}/8")
Dir.chdir("#{TOP}/8")
def t; r = yield; p r; rescue Exception => e; puts "#{e.class}: #{e.message}"; end
D = "ab\ncd\n\n\n\nef\r\ngh--ij--\nend"
File.write("a", D)
[[], ["\n"], [""], [nil], [3], ["", 2], [nil, 4], ["--"], ["--", 5], [-1], ["", nil], [0], ["\n", 0], ["b\nc"], ["", 100], ["\n", -1]].each { |a| [false, true].each { |c| f = File.open("a"); r = []; 40.times { x = f.gets(*a, chomp: c); r << x; break if x.nil? || x == "" }; p [a, c, r, f.lineno, $., f.pos] } }
f = File.open("a"); t { f.gets(1,2,3) }; t { f.gets(:a) }; t { f.gets("a", "b") }; t { f.gets(1.5) }; t { f.gets(foo: 1) }; t { f.gets("a", nil) }

puts "-- readlines_neg_limit"
Dir.mkdir("#{TOP}/9")
Dir.chdir("#{TOP}/9")
File.write("a","ab\ncd\n")
p File.open("a") { |f| f.readlines(-1) }

puts "-- each_line_neg_limit"
Dir.mkdir("#{TOP}/10")
Dir.chdir("#{TOP}/10")
File.write("a","ab\ncd\n")
File.open("a") { |f| n = 0; f.each_line(-1) { |l| p l; break if (n += 1) > 5 } }

puts "-- each_line_forms"
Dir.mkdir("#{TOP}/11")
Dir.chdir("#{TOP}/11")
def t; r = yield; p r; rescue Exception => e; puts "#{e.class}: #{e.message}"; end
File.write("a","ab\ncd\n\nef")
[[], [""], [nil], [2], ["b", 1], ["d", chomp: true]].each { |a| kw = a.last.is_a?(Hash) ? a.pop : {}; File.open("a") { |f| p f.each_line(*a, **kw).to_a, f.lineno; f.rewind; p f.readlines(*a, **kw) }; t { File.readlines("a", *a, **kw) }; t { File.foreach("a", *a, **kw).to_a } }
File.open("a") { |f| t { f.each_line(0) {} }; t { f.readlines(0) }; t { f.each_line(0) } }; t { File.readlines("a", 0) }; t { File.foreach("a", 0) {} }

puts "-- rs_global"
Dir.mkdir("#{TOP}/12")
Dir.chdir("#{TOP}/12")
File.write("a","ab;cd;ef\n")
$VERBOSE = nil
$/ = ";"; f = File.open("a"); p f.gets, f.readlines; f.rewind; p f.each_line.to_a; p "x;".chomp; $/ = nil; f.rewind; p f.gets; p f.gets

puts "-- lineno"
Dir.mkdir("#{TOP}/13")
Dir.chdir("#{TOP}/13")
File.write("a","1\n2\n3\n4\n"); File.write("b","x\ny\n")
f = File.open("a"); g = File.open("b"); f.gets; p $.; g.gets; g.gets; p $., f.lineno; f.lineno = 10; p $.; f.gets; p $., f.lineno; f.readlines; p $.; f.gets; p $., f.lineno; f.rewind; p f.lineno, $.; f.each_line { p $. }; File.foreach("b") { p $. }; p $.; $. = 5; p $., f.lineno
f.rewind; f.readline; p $_; f.each_line {}; p $_; f.gets; p $_

puts "-- dollar_underscore"
Dir.mkdir("#{TOP}/14")
Dir.chdir("#{TOP}/14")
File.write("a","1\n2\n")
f = File.open("a"); f.gets; p $_; print; def m(f) = (f.gets; p $_); m(f); p $_; f.gets; p $_
f.rewind; while f.gets; print "-", $_; end
$stdin.reopen("a"); while gets; print "+", $_; end

puts "-- write_each_line_middle"
Dir.mkdir("#{TOP}/15")
Dir.chdir("#{TOP}/15")
File.write("a","1\n2\n3\n")
f = File.open("a","r+"); f.each_line { |l| p l; f.write "X\n" if l == "1\n" }; f.rewind; p f.read

puts "-- write_multi"
Dir.mkdir("#{TOP}/16")
Dir.chdir("#{TOP}/16")
f = File.open("a","w"); p f.write("a", 1, :b, nil), f.print("x", 2), (f << 1 << "z").class, f.puts([1,[2,[nil]]]), f.puts, f.puts([]), f.puts(nil), f.putc("あ"), f.putc(65), f.putc(321); f.close; p File.read("a")

puts "-- print_sep"
Dir.mkdir("#{TOP}/17")
Dir.chdir("#{TOP}/17")
$VERBOSE = nil
$, = "-"; $\ = "!"; File.open("a","w") { |f| f.print 1, 2; f.puts 3; f.write 4 }; $, = $\ = nil; p File.read("a")

puts "-- unflushed_visible"
Dir.mkdir("#{TOP}/18")
Dir.chdir("#{TOP}/18")
f = File.open("a","w"); f.write "abc"; f.flush; p File.read("a"), File.size("a"), f.size, f.pos

puts "-- dev_full"
Dir.mkdir("#{TOP}/19")
Dir.chdir("#{TOP}/19")
def t; r = yield; p r; rescue Exception => e; puts "#{e.class}: #{e.message}"; end
f = File.open("/dev/full","w"); f.sync = true; t { f.write "x" }; t { f.puts "x" }; t { f.syswrite "x" }; t { f.close }
t { File.write("/dev/full", "x" * 10) }

puts "-- read_nonblock_buf"
Dir.mkdir("#{TOP}/20")
Dir.chdir("#{TOP}/20")
r, w = IO.pipe; b = +"q"; w << "ab"; p r.read_nonblock(5, b), b; p r.read_nonblock(5, b, exception: false), b; w.close; (r.read_nonblock(5, b) rescue p $!); p b

puts "-- copy_stream"
Dir.mkdir("#{TOP}/21")
Dir.chdir("#{TOP}/21")
def t; r = yield; p r; rescue Exception => e; puts "#{e.class}: #{e.message}"; end
File.write("a", "0123456789" * 5000)
t { IO.copy_stream("a", "b") }; p File.size("b")
f = File.open("a"); f.read(3); g = File.open("b","w"); t { IO.copy_stream(f, g, 10) }; p f.pos, g.pos; t { IO.copy_stream(f, g, 5, 1) }; p f.pos; g.close; p File.read("b")
t { IO.copy_stream(f, "b", 0) }; t { IO.copy_stream(f, "b", -1) }; t { IO.copy_stream("a", "b", nil, 49990) }; p File.read("b"); t { IO.copy_stream("nope", "b") }; t { IO.copy_stream(3, "b") }
class S; def initialize(s) = @s = s; def read(n, b = nil) = (r = @s.slice!(0, n); r = nil if r.empty?; b && r ? b.replace(r) : r); end
t { IO.copy_stream(S.new(+"hello"), "b") }; p File.read("b")
class W; def write(s) = (@a = (@a||0) + 2; [s.size, 2].min); attr_reader :a; end
w = W.new; t { IO.copy_stream(S.new(+"hello"), w) }
f = File.open("a"); t { IO.copy_stream(f, f) }

puts "-- getc_utf8"
Dir.mkdir("#{TOP}/22")
Dir.chdir("#{TOP}/22")
File.binwrite("a", "aあ\xE3\x81")
f = File.open("a"); p f.getc, f.getc, f.getc&.bytes, f.getc; f.rewind; p f.each_char.map(&:bytesize), f.readbyte rescue p $!
f.rewind; p f.gets(2).bytes, f.getbyte
f.rewind; begin; 20.times { f.readchar }; rescue EOFError => e; p e.message; end

puts "-- limit_utf8"
Dir.mkdir("#{TOP}/23")
Dir.chdir("#{TOP}/23")
File.write("a", "ああああ\nいい")
(1..8).each { |n| f = File.open("a"); r = []; while (x = f.gets(n)); r << x; end; p r }

puts "-- pread"
Dir.mkdir("#{TOP}/24")
Dir.chdir("#{TOP}/24")
def t; r = yield; p r; rescue Exception => e; puts "#{e.class}: #{e.message}"; end
File.write("a","0123456789")
f = File.open("a","r+"); f.read(2); f.ungetc "Z"; t { f.pread(3, 5) }; t { f.pread(3, 50) }; t { f.pread(0, 50) }; t { f.pread(-1, 0) }; t { f.read(3) }; t { f.pwrite("ab", 8) }; p f.pos; t { f.pread(3, -1) }; p f.pos; r, w = IO.pipe; w << "abc"; t { r.pread(1, 0) }

puts "-- seek_forms"
Dir.mkdir("#{TOP}/25")
Dir.chdir("#{TOP}/25")
def t; r = yield; p r; rescue Exception => e; puts "#{e.class}: #{e.message}"; end
File.write("a","0123456789")
f = File.open("a"); t { f.seek(3) }; p f.pos; t { f.seek(-2, :END) }; p f.pos; t { f.seek(-2, :CUR) }; p f.pos; t { f.seek(-100, :CUR) }; p f.pos; t { f.seek(-1) }; t { f.pos = -1 }; t { f.seek(1, :FOO) }; t { f.seek(1, 9) }; t { f.seek(nil) }; t { f.seek("a") }; t { f.seek(2.9) }; p f.pos; t { f.pos = 3.5 }; p f.pos; t { f.seek(100) }; t { f.read }; t { f.read(1) }; t { f.eof? }; t { f.seek(0, IO::SEEK_DATA) }; t { f.seek(0, IO::SEEK_HOLE) }; p f.pos
r, w = IO.pipe; t { r.pos }; t { r.seek 0 }; t { r.rewind }

puts "-- select"
Dir.mkdir("#{TOP}/26")
Dir.chdir("#{TOP}/26")
def t; r = yield; p r; rescue Exception => e; puts "#{e.class}: #{e.message}"; end
r, w = IO.pipe
t { IO.select([r], nil, nil, 0) }; t { IO.select([r], [w], nil, 0) == [[], [w], []] }; w << "ab\ncd"; r.gets; t { IO.select([r], nil, nil, 0) == [[r], [], []] }; t { IO.select(1) }; t { IO.select([1]) }; t { IO.select([r], nil, nil, -1) }; t { IO.select(nil, nil, nil, 0.01) }; t { IO.select([r], nil, [1], 0) }; w.close; r.read; t { IO.select([r], nil, nil, 1) == [[r], [], []] }; r.close; t { IO.select([r], nil, nil, 0) }; t { IO.select([w], nil, nil, "a") }

puts "-- select_wakes"
Dir.mkdir("#{TOP}/27")
Dir.chdir("#{TOP}/27")
r, w = IO.pipe; IO.popen("sleep 0.3; echo hi") { |c| t = Time.now; p IO.select([c, r], nil, nil, 5) == [[c], [], []], Time.now - t < 2; p c.gets }

puts "-- wait_methods"
Dir.mkdir("#{TOP}/28")
Dir.chdir("#{TOP}/28")
r, w = IO.pipe
p r.wait_readable(0), w.wait_writable(0) == w, r.wait(0), (r.wait(0.01)); w << "a"; p r.wait(0) == r, r.wait_readable == r

