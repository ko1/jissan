# File / Dir / IO forms railsbench and its libraries use.  Run on CRuby and on garuby; every line must agree.
require "tmpdir"
D = "#{Dir.tmpdir}/garuby-file1-#{Process.pid}"
Dir.mkdir(D)
def t(n)
  r = yield
  puts "#{n}: #{r.inspect.gsub(D, "D")}"
rescue Exception => e
  puts "#{n}: #{e.class}: #{e.message.lines.first.to_s.strip.gsub(D, "D")[0, 140]}"
end
P = "#{D}/a.txt"
t("open w block") { File.open(P, "w") { |f| f << "one\n" << "two\nthree"; f.write("!", "\n"); f.class } }
t("read") { [File.read(P), IO.read(P, 3), File.binread(P, 3, 4), IO.binread(P).size] }
t("readlines") { [File.readlines(P), File.readlines(P, chomp: true), IO.readlines(P).size] }
t("open r") { f = File.open(P); a = [f.gets, f.read(3), f.pos, f.eof?, f.seek(0), f.readline, f.path, f.fileno.class, f.closed?]; f.close; a << f.closed? }
t("rb") { File.open(P, "rb") { |f| [f.read(4), f.external_encoding.to_s, f.seek(-2, IO::SEEK_END), f.read, f.read, f.read(1)] } }
t("mode with encoding") { File.open(P, "r:bom|utf-8") { |f| f.external_encoding } }
t("readline at eof") { File.open(P) { |f| f.read; f.readline } }
t("append") { File.open(P, "a") { |f| f.puts "x" }; File.read(P)[-3..] }
t("flags") { File.open("#{D}/n", File::RDWR | File::CREAT | File::EXCL, 0o600) { |f| f.flock(File::LOCK_EX); f.stat.size } }
t("no file") { File.open("#{D}/none") }
t("File.new fd") { File.open(P) { |f| g = File.new(f.fileno, autoclose: false, path: "zz"); g.path } }
t("each_line") { File.open(P) { |f| f.each_line.map(&:size) } }
t("File.x") { [File.split(P), File.symlink?(P), File.realpath("#{D}/../#{File.basename(D)}/a.txt"), File.mtime(P).class, File.path(P), File.stat(P).file?] }
t("FileTest") { [FileTest.exist?(P), FileTest.symlink?(P), FileTest.directory?(D)] }
Dir.mkdir("#{D}/s"); Dir.mkdir("#{D}/s/t"); %w[s/b.rb s/a.rb s/t/c.rb .h].each { |x| File.write("#{D}/#{x}", "") }
t("each_child") { r = []; Dir.each_child("#{D}/s") { |x| r << x }; r.sort }
t("foreach") { Dir.foreach("#{D}/s").to_a.sort }
t("Dir.open") { d = Dir.open("#{D}/s"); r = d.each_child.to_a.sort; d.close; [r, d.path] }
t("glob") { [Dir.glob("#{D}/**/*.rb"), Dir.glob("{s,s/t}", base: D), Dir["#{D}/s/*.rb", "#{D}/n"], Dir.glob("**/", base: D), Dir.glob("*", File::FNM_DOTMATCH, base: D), Dir.glob("s/[ab].rb", base: D), Dir.glob("#{D}/zz*")] }
t("IO consts") { [IO::READABLE, IO::WRITABLE, IO::PRIORITY] }
t("errors") { [IOError.superclass, EOFError.superclass, IO::TimeoutError.superclass, Errno::EMFILE.superclass, Errno::EAGAIN::Errno] }
t("closed") { f = File.open(P); f.close; f.read }
t("popen") { IO.popen(["echo", "hi"]) { |i| i.read } }
t("STDIN") { STDIN.equal?($stdin) }
t("stdout") { [$stdout.respond_to?(:close), $stdout.fileno, $stdout.sync.class] }
system("rm", "-r", D)
