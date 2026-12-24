# file_paths: IO, File and Dir against CRuby: the cases of the review of rails-1d (2026-12-24), each in a directory of its own.
require "tmpdir"
$VERBOSE = nil
TOP = Dir.mktmpdir("garuby-file_paths")
at_exit { Dir.chdir("/"); require "fileutils"; FileUtils.rm_rf(TOP) }

puts "-- file_size_first"
Dir.mkdir("#{TOP}/0")
Dir.chdir("#{TOP}/0")
f = File.open("a","w"); f.write "abc"; p f.size

puts "-- file_mtime_first"
Dir.mkdir("#{TOP}/1")
Dir.chdir("#{TOP}/1")
f = File.open("a","w"); p f.mtime.class, f.lstat.class

puts "-- truncate"
Dir.mkdir("#{TOP}/2")
Dir.chdir("#{TOP}/2")
def t; r = yield; p [r, File.size("a")]; rescue Exception => e; puts "#{e.class}: #{e.message}"; p File.size("a"); end
File.write("a","0123456789")
f = File.open("a","r+"); t { f.truncate(-1) }; t { File.truncate("a", -1) }; t { f.truncate 4 }; t { f.truncate 8 }; t { File.truncate("a", 2) }; t { File.truncate("a", 2.9) }; t { File.truncate("a", nil) }; t { f.truncate "x" }; t { File.truncate("nope", 1) }; p File.read("a")

puts "-- flock"
Dir.mkdir("#{TOP}/3")
Dir.chdir("#{TOP}/3")
f = File.open("a","w"); g = File.open("a","w")
p f.flock(File::LOCK_EX), g.flock(File::LOCK_EX | File::LOCK_NB), f.flock(File::LOCK_UN), g.flock(File::LOCK_SH | File::LOCK_NB), f.flock(File::LOCK_SH|File::LOCK_NB), f.flock(File::LOCK_EX|File::LOCK_NB), f.flock(File::LOCK_UN|File::LOCK_NB)
g.close; p f.flock(File::LOCK_EX|File::LOCK_NB); h = f.dup; f.close; g = File.open("a"); p g.flock(File::LOCK_EX|File::LOCK_NB); h.close; p g.flock(File::LOCK_EX|File::LOCK_NB)

puts "-- utime"
Dir.mkdir("#{TOP}/4")
Dir.chdir("#{TOP}/4")
File.write("a","x"); t = Time.at(1000000000, 123456789, :nsec)
p File.utime(t, t + 1, "a"); s = File.stat("a"); p s.atime.to_i, s.mtime.nsec, s.atime.nsec, s.mtime.to_i
File.utime(0, 1.5, "a"); p File.mtime("a").to_f, File.atime("a").to_i; File.chmod(0200, "a"); p((File.utime(5, 5, "a") rescue $!)); p File.mtime("a").to_i
p((File.utime(1,1,"nope") rescue $!)); p((File.utime("x",1,"a") rescue $!)); p((File.utime(-5,-5,"a") rescue $!)); p File.mtime("a").to_i
File.symlink("a","l"); m = File.lstat("l").mtime; File.lutime(77, 77, "l"); p File.lstat("l").mtime.to_i, File.mtime("a").to_i
Dir.mkdir("d"); File.utime(9,9,"d"); p File.mtime("d").to_i
File.mkfifo("ff"); File.utime(9,9,"ff"); p File.mtime("ff").to_i

puts "-- join"
Dir.mkdir("#{TOP}/5")
Dir.chdir("#{TOP}/5")
def t; r = yield; p r; rescue Exception => e; puts "#{e.class}: #{e.message}"; end
[[],["a"],["a","b"],["a/","b"],["a","/b"],["a/","/b"],["a//","b"],["a","//b"],["a//","//b"],["",""],["","a"],["a",""],["/","a"],["/"],["a",["b",["c"]]],[[]],["a",[]],["a","","b"],["a/",""],["/","/"],["a","b/"],["a",nil],["a",:b],["a",1],["//","a"], ["",""  ,""]].each { |x| t { File.join(*x) } }
a = ["x"]; a << a; t { File.join(a) }; s = +"a"; r = File.join(s); r << "z"; p s

puts "-- glob"
Dir.mkdir("#{TOP}/6")
Dir.chdir("#{TOP}/6")
%w[a b.rb .h .hd c.txt D.TXT a[b] a{b} あ.rb x*y].each { |x| x == ".hd" ? Dir.mkdir(x) : File.write(x, "") }
Dir.mkdir("d"); Dir.mkdir("d/e"); Dir.mkdir("d/.s"); File.write("d/f.rb",""); File.write("d/e/g.rb",""); File.write("d/.s/k.rb",""); File.write("d/.z",""); File.symlink("d","ld"); File.symlink("..","d/up"); File.symlink("nope","dang"); File.write(".hd/q.rb","")
["*","**","**/","**/*","**/*.rb","*.rb","d/*","d/**","d/**/","d/**/*","{a,b.rb}","{d,ld}/*.rb","{a,nope}","[a-c]*","[!a]*","[^a]*","?","??","a\\[b\\]","a\\{b\\}","x\\*y",".*","./*","./**/*.rb","d/","d//","d//*","*/","*/*","*/e","**/e","**/e/*","**/.*","**/**/*.rb","ld/**/*.rb","ld/*","d/{e,f.rb}","{,d/}*.rb","d/./f.rb","d/../a","d/up/a","*.{rb,txt}","*.TXT","","/","dang","{dang,a}","nope/*","d/e/..","**/f.rb","d/*/","{d/**/,}*.rb","[","[a","a]","*[*]*","\\a","{a","a}","{a,{b.rb,c.txt}}","D*","d*","**/*/","*/.","*/..",".","..","{.,..}/a","あ*","?.rb","[あ]*","d/**/g.rb","**a","a**","d/**e","**/d/**/*","ld/","ld/**/","d/up/**/*.rb"].each { |g| [0, File::FNM_DOTMATCH, File::FNM_CASEFOLD, File::FNM_EXTGLOB].each { |f| puts "#{g.inspect} #{f} #{(Dir.glob(g, f) rescue [$!.class, $!.message]).inspect}" } }
p Dir.glob("*.rb", base: "d"), Dir.glob("**/*", base: "d"), Dir.glob("*", base: "nope"), Dir.glob("*", base: ""), Dir.glob("/", base: "d"), Dir.glob(".", base: "d"), Dir.glob("d/*.rb", base: Dir.pwd), Dir.glob(["*.rb","d/*.rb"]), Dir["*.rb","a"], Dir["{b,c}*"], Dir.glob("*.rb", sort: false).sort, Dir["*.rb", base: "d"], Dir.glob("**/", base: "d"), Dir.glob("", base: "d")
p((Dir.glob(nil) rescue $!), (Dir.glob(3) rescue $!), (Dir.glob("a\0b") rescue $!), (Dir.glob("*", "x") rescue $!), (Dir.glob("*", sort: 1) rescue $!), (Dir.glob("*", foo: 1) rescue $!)); r = []; p Dir.glob("*.rb") { |x| r << x }, r

puts "-- fnmatch_args"
Dir.mkdir("#{TOP}/7")
Dir.chdir("#{TOP}/7")
def t; r = yield; p r; rescue Exception => e; puts "#{e.class}: #{e.message}"; end
t { File.fnmatch(nil, "a") }; t { File.fnmatch("a", nil) }; t { File.fnmatch("a", "a", nil) }; t { File.fnmatch("a", "a", 1.5) }; t { File.fnmatch(:a, "a") }; t { File.fnmatch?("a", "a") }; t { File.fnmatch("a") }

puts "-- dir_new_later_files"
Dir.mkdir("#{TOP}/8")
Dir.chdir("#{TOP}/8")
Dir.mkdir("d"); d = Dir.new("d"); File.write("d/x",""); p d.children, d.read.class

puts "-- exist_race"
Dir.mkdir("#{TOP}/9")
Dir.chdir("#{TOP}/9")
p File.exist?("a"); File.write("a",""); p 300.times.count { File.exist?("a") }

