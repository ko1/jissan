# Thousands of generated paths through every method of Pathname that does not touch the file system, against CRuby.
# One line per method: a checksum of what it returned (or raised) for all paths; set PATHNAME_DUMP=1 to see each result.
require "pathname"
$s = 12345
def rnd(n)
  $s = ($s * 1103515245 + 12345) & 0x7fffffff
  ($s >> 8) % n
end
SEG = ["a", "b", ".", "..", "x.rb", ".h", "a.b.c", "é", "foo.tar.gz", "..a", "a..", "c d", "bar."]  # (a "~" would be expand_path-ed to $HOME: File.expand_path of a BINARY path raises in CRuby when $HOME is UTF-8, see docs/todo.md)
SEP = ["/", "/", "/", "//", "///"]
def gen
  s = +""
  s << SEP[rnd(5)] if rnd(3) == 0
  (rnd(5)).times { |i| s << SEG[rnd(SEG.size)]; s << SEP[rnd(5)] if i < 4 && rnd(5) != 0 }
  s << SEP[rnd(5)] if rnd(4) == 0
  s = s.b if rnd(10) == 0
  s
end
paths = %w[/ // . .. ./ a a/ /a].map(&:dup) + Array.new((ENV["PATHNAME_N"] || 300).to_i) { gen }  # 3,000+ by PATHNAME_N (a GC stress run of that is too long)
UNARY = %i[to_s inspect absolute? relative? root? basename dirname extname cleanpath parent each_filename split path to_path freeze sub_ext_x]
fails = Hash.new(0)
sums = Hash.new(7)
def mix(sum, str)
  str.each_byte { |b| sum = (sum * 31 + b) & 0xffffffff }
  sum
end
def run(name, sums, dump)
  r = begin
    yield
  rescue => e
    "#{e.class}: #{e.message}"
  end
  r = r.to_a if r.is_a?(Enumerator)
  s = r.inspect
  puts "#{name}: #{s}" if dump
  sums[name] = mix(sums[name], s)
end
dump = ENV["PATHNAME_DUMP"]
paths.each_with_index do |p, i|
  pn = Pathname.new(p)
  q = Pathname.new(paths[(i * 7 + 3) % paths.size])
  run("to_s", sums, dump) { pn.to_s }
  run("inspect", sums, dump) { pn.inspect }
  run("absolute?", sums, dump) { pn.absolute? }
  run("relative?", sums, dump) { pn.relative? }
  run("root?", sums, dump) { pn.root? }
  run("basename", sums, dump) { pn.basename }
  run("basename(.rb)", sums, dump) { pn.basename(".rb") }
  run("dirname", sums, dump) { pn.dirname }
  run("extname", sums, dump) { pn.extname }
  run("cleanpath", sums, dump) { pn.cleanpath }
  run("cleanpath(true)", sums, dump) { pn.cleanpath(true) }
  run("parent", sums, dump) { pn.parent }
  run("each_filename", sums, dump) { pn.each_filename }
  run("split", sums, dump) { pn.split }
  run("sub_ext", sums, dump) { pn.sub_ext(".zz") }
  run("sub_ext('')", sums, dump) { pn.sub_ext("") }
  run("sub", sums, dump) { pn.sub("a", "Z") }
  run("sub(re)", sums, dump) { pn.sub(/[ab]+/) { |m| m.upcase } }
  run("+", sums, dump) { pn + q }
  run("+str", sums, dump) { pn + "x/y" }
  run("/", sums, dump) { pn / q }
  run("join", sums, dump) { pn.join(q, "z") }
  run("<=>", sums, dump) { pn <=> q }
  run("<=>self", sums, dump) { pn <=> pn }
  run("<=>str", sums, dump) { pn <=> "a" }
  run("==", sums, dump) { [pn == q, pn == pn.dup, pn == "a", pn.eql?(Pathname.new(p)), pn === q, pn.hash == Pathname.new(p).hash] }
  run("relative_path_from", sums, dump) { pn.relative_path_from(q) }
  run("relative_path_from(.)", sums, dump) { pn.relative_path_from(Pathname.new(".")) }
  run("ascend", sums, dump) { pn.ascend.to_a }
  run("descend", sums, dump) { pn.descend.to_a }
  run("expand_path", sums, dump) { pn.expand_path("/base") }
  run("fnmatch", sums, dump) { [pn.fnmatch("*"), pn.fnmatch?("**/*.rb", File::FNM_PATHNAME)] }
  run("freeze", sums, dump) { [pn.dup.freeze.frozen?, pn.dup.freeze.to_s.frozen?, pn.frozen?] }
  run("Pathname()", sums, dump) { Pathname(pn).equal?(pn) }
  run("mountpoint?", sums, dump) { pn.root? ? pn.mountpoint? : :skip }
  run("to_s dup", sums, dump) { s = pn.to_s; s << "x"; pn.to_s == p }
end
# errors
run("new(nil)", sums, dump) { Pathname.new(nil) }
run("new(1)", sums, dump) { Pathname.new(1) }
run("new(null)", sums, dump) { Pathname.new("a\0b") }
run("new(utf16)", sums, dump) { Pathname.new("ab".encode("UTF-16LE")) }
run("Pathname(to_path)", sums, dump) { o = Object.new; def o.to_path = "q/r"; Pathname(o) }
run("Pathname(File)", sums, dump) { Pathname.new(Pathname.new("z")) }
run("+nil", sums, dump) { Pathname.new("a") + nil }
run("relative_path_from abs/rel", sums, dump) { Pathname.new("/a").relative_path_from(Pathname.new("b")) }
run("bad @path", sums, dump) { x = Pathname.new("a"); x.instance_variable_set(:@path, 1); x.root? }
run("null @path", sums, dump) { x = Pathname.new("a"); x.instance_variable_set(:@path, "a\0"); x.sub("a", "b") }
run("private", sums, dump) { Pathname.private_instance_methods(false).sort }
run("public", sums, dump) { Pathname.instance_methods(false).sort }
run("singleton", sums, dump) { Pathname.singleton_methods.sort }
run("consts", sums, dump) { Pathname.constants.sort }
run("Kernel#Pathname", sums, dump) { Kernel.private_instance_methods.include?(:Pathname) }
run("arity", sums, dump) { %i[<=> sub sub_ext root? absolute? + join cleanpath].map { |m| Pathname.instance_method(m).arity } }
sums.each { |k, v| puts "#{k}: #{v}" } unless dump
