# The Pathname methods that use the file system, in a directory of its own.
require "pathname"
def t(label)
  r = yield
  r = r.map { |x| Pathname === x ? x.to_s : x } if Array === r
  r = r.to_s if Pathname === r
  puts "#{label}: #{r.inspect}"
rescue => e
  puts "#{label}: #{e.class}: #{e.message.gsub(/#{Regexp.escape(Dir.tmpdir)}\/\S*/, "<dir>")}"
end
Pathname.mktmpdir do |dir|
  d = dir
  t("class") { d.class }
  t("mkpath") { (d + "a/b/c").mkpath.class }
  t("mkpath again") { (d + "a/b/c").mkpath.class }
  f = d + "a/f.txt"
  t("write") { f.write("one\ntwo\nthree\n") }
  t("read") { f.read }
  t("binread") { f.binread(3) }
  t("readlines") { f.readlines(chomp: true) }
  t("each_line") { f.each_line.map(&:chomp) }
  t("size") { f.size }
  t("size?") { [f.size?, (d + "nope").size?] }
  t("zero?/empty?") { [f.zero?, f.empty?, (d + "a/b/c").empty?, (d + "a/b").empty?] }
  t("file?/directory?") { [f.file?, f.directory?, (d + "a").directory?, (d + "x").exist?] }
  t("exist?") { [f.exist?, (d + "zz").exist?] }
  t("ftype") { [f.ftype, (d + "a").ftype] }
  t("binwrite") { (d + "a/g.bin").binwrite("\xff\x00".b) }
  t("binread g") { (d + "a/g.bin").binread.bytes }
  t("open w") { (d + "a/h.txt").open("w") { |io| io.puts "hi" } }
  t("open r") { (d + "a/h.txt").open { |io| io.read } }
  t("children") { (d + "a").children.map { |c| c.relative_path_from(d) }.sort }
  t("children(false)") { (d + "a").children(false).sort }
  t("each_child") { (d + "a").each_child.map { |c| c.basename }.sort }
  t("entries") { (d + "a").entries.sort }
  t("each_entry") { r = []; (d + "a").each_entry { |e| r << e }; r.sort }
  t("glob") { (d + "a").glob("*.txt").map { |x| x.basename }.sort }
  t("Pathname.glob") { Pathname.glob((d + "a/*").to_s).map { |x| x.basename }.sort }
  t("Pathname.glob base") { Pathname.glob("*", base: (d + "a").to_s).sort }
  t("find") { (d + "a").find.map { |x| x.relative_path_from(d) }.sort }
  t("find prune") { r = []; (d + "a").find { |x| Find.prune if x.basename.to_s == "b"; r << x.relative_path_from(d) }; r.sort }
  t("rename") { (d + "a/h.txt").rename(d + "a/i.txt") }
  t("rename check") { (d + "a/i.txt").exist? }
  t("make_symlink") { (d + "ln").make_symlink("a/f.txt") }
  t("symlink?") { [(d + "ln").symlink?, f.symlink?] }
  t("readlink") { (d + "ln").readlink }
  t("realpath") { (d + "ln").realpath == f.realpath }
  t("realdirpath") { (d + "a/new").realdirpath == (d + "a").realpath + "new" }
  t("make_link") { (d + "hard").make_link(f) }
  t("stat nlink") { f.stat.nlink }
  t("lstat") { (d + "ln").lstat.symlink? }
  t("chmod") { f.chmod(0o600) }
  t("mode") { f.stat.mode & 0o777 }
  t("readable etc") { [f.readable?, f.writable?, f.executable?, f.owned?, f.world_readable?.nil?] }
  t("truncate") { f.truncate(3); f.read }
  t("utime") { f.utime(Time.at(1000), Time.at(2000)); [f.atime.to_i, f.mtime.to_i] }
  t("mkdir") { (d + "m").mkdir }
  t("mkdir again") { (d + "m").mkdir }
  t("rmdir") { (d + "m").rmdir }
  t("opendir") { (d + "a").opendir { |dd| dd.children.sort } }
  t("unlink file") { (d + "hard").unlink }
  t("delete dir") { (d + "a/b/c").delete }
  t("unlink missing") { (d + "nope").unlink }
  t("fnmatch") { [f.fnmatch("*.txt"), f.fnmatch?("*/f.txt", File::FNM_PATHNAME)] }
  t("expand_path") { Pathname("x").expand_path(d).relative_path_from(d) }
  t("getwd") { Pathname.getwd.class }
  t("pwd") { Pathname.pwd == Pathname.getwd }
  t("rmtree") { (d + "a").rmtree.class }
  t("rmtree check") { (d + "a").exist? }
  t("read missing") { (d + "nope").read }
end
t("mktmpdir no block") { x = Pathname.mktmpdir; r = x.directory?; x.rmdir; r }
