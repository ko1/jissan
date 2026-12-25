# io_open: IO, File and Dir against CRuby: the cases of the review of rails-1d (2026-12-24), each in a directory of its own.
require "tmpdir"
$VERBOSE = nil
TOP = Dir.mktmpdir("garuby-io_open")
at_exit { Dir.chdir("/"); require "fileutils"; FileUtils.rm_rf(TOP) }

puts "-- modes_table"
Dir.mkdir("#{TOP}/0")
Dir.chdir("#{TOP}/0")
def t(*l); r = yield; puts "#{l.inspect} #{r.inspect}"; rescue Exception => e; puts "#{l.inspect} #{e.class}: #{e.message}"; end
%w[r w a r+ w+ a+ rb wb ab rb+ r+b wb+ w+b ab+ rt wt rt+ rbt rw wr x wx wbx w+x ax rx r++ rbb R a++ r:utf-8 r:utf-8:utf-8 rb:utf-8 r+:utf-8 r:bom|utf-8 w:bom|utf-8 r: r:nope r:-].each { |m| $VERBOSE = nil; File.write("a","abc\ndef\n"); t(m) { File.open("a", m) { |f| r = []; r << (f.gets rescue $!.message); r << (f.write("X") rescue $!.message); r << (f.pos rescue $!.message); r << f.binmode?; r } }; p File.read("a") }
["", nil, "w", "wx"].each { |m| t(m) { File.open("new#{m.inspect.size}", m) { 1 } } }

puts "-- flags_table"
Dir.mkdir("#{TOP}/1")
Dir.chdir("#{TOP}/1")
def t(*l); r = yield; puts "#{l.inspect} #{r.inspect}"; rescue Exception => e; puts "#{l.inspect} #{e.class}: #{e.message}"; end
F = File
acc = {r: F::RDONLY, w: F::WRONLY, rw: F::RDWR}; ex = {creat: F::CREAT, excl: F::EXCL, trunc: F::TRUNC, app: F::APPEND}
acc.each { |an, a| 16.times { |b| names = [an]; fl = a; ex.each_with_index { |(n, v), i| (fl |= v; names << n) if b[i] == 1 }
 [true, false].each { |there| File.delete("a") if File.exist?("a"); File.write("a","abc\n") if there; t(*names, there) { File.open("a", fl) { |f| r = []; r << (f.read(1) rescue $!.message); r << (f.write("X") rescue $!.message); r << (f.pos rescue $!.message); r } }; puts "  " + (File.exist?("a") ? File.read("a").inspect : "none") } } }

puts "-- crlf_text"
Dir.mkdir("#{TOP}/2")
Dir.chdir("#{TOP}/2")
File.binwrite("a","x\r\ny\r\n"); p File.open("a","rt", &:read), File.open("a","r", universal_newline: true, &:gets), File.open("a", "r", &:read)
File.open("a","wt") { |f| f.write "p\nq" }; p File.binread("a")

puts "-- write_forms"
Dir.mkdir("#{TOP}/3")
Dir.chdir("#{TOP}/3")
def t(*l); r = yield; puts "#{l.inspect} #{r.inspect} #{File.read("a").inspect}"; rescue Exception => e; puts "#{l.inspect} #{e.class}: #{e.message} #{File.read("a").inspect}"; end
File.write("a","0123456789")
t(1) { File.write("a", "XY", 3) }; t(2) { File.write("a", "Z", 20) }; t(3) { File.write("a", "W", 0) }; t(4) { File.write("a", "V", mode: "a") }; t(5) { File.write("a", "U", 2, mode: "r+") }; t(6) { File.write("a", 12) }; t(7) { File.write("a", nil) }; t(8) { File.write("a", :q) }
t(9) { File.binwrite("a", "abc", 1) }; t(10) { IO.write("a", "n") }; t(11) { File.write("a", "n", -1) }; t(12) { File.write("a", "p", foo: 1) }; t(13) { File.write("a", "p", 1, mode: "w") }; t(14) { File.write("a", "p", nil) }; t(15) { File.write("a","q", flags: File::APPEND) }

puts "-- nul_everywhere"
Dir.mkdir("#{TOP}/4")
Dir.chdir("#{TOP}/4")
def t(*l); r = yield; puts "#{l.inspect} #{r.inspect}"; rescue Exception => e; puts "#{l.inspect} #{e.class}: #{e.message}"; end
s = "a\0b"; File.write("a","x")
%i[open read binread readlines exist? file? directory? stat lstat size zero? readable? writable? expand_path basename dirname extname delete realpath readlink mtime ftype symlink? path split absolute_path].each { |m| t(m) { File.__send__(m, s) } }
t(:rename) { File.rename(s, "q") }; t(:symlink) { File.symlink("a", s) }; t(:link) { File.link("a", s) }; t(:chmod) { File.chmod(0600, s) }; t(:utime) { File.utime(nil, nil, s) }; t(:trunc) { File.truncate(s, 0) }; t(:write) { File.write(s, "") }; t(:mkfifo) { File.mkfifo(s) }; t(:join) { File.join("a", s) }; t(:fnm) { File.fnmatch("a*", s) }
%i[mkdir rmdir children entries exist? empty? chdir open glob].each { |m| t(m) { Dir.__send__(m, s) } }
t(:sys) { system("echo a\0b") }; t(:sys2) { system("echo", s) }; t(:popen) { IO.popen(s) { } }; t(:popen2) { IO.popen(["echo", s]) { } }; t(:bq) { `#{s}` }; t(:popen3) { IO.popen({"A\0" => "b"}, "true") {} }
p Dir.children(".").sort, File.read("a")

puts "-- popen_block_value"
Dir.mkdir("#{TOP}/5")
Dir.chdir("#{TOP}/5")
p IO.popen("echo a") { |f| 7 }, IO.popen("cat", "w") { |f| f.write "zz"; 8 }
begin; IO.popen("cat </dev/null") { |f| raise "x" }; rescue => e; p e.message, $?.class; end

