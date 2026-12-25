# The options of a conversion (`invalid:`, `undef:`, `replace:`, `fallback:`, `xml:`) and of line ends, of an IO.
require "tmpdir"
$VERBOSE = nil
Dir.mktmpdir do |dir|
  Dir.chdir(dir) do
    def t(n) = (r = yield; p [n, r])
    def tt(n); yield; rescue Exception; p [n, $!.class, $!.message]; end
    u = "aあ\u{1F600}<&\">\n"
    [{undef: :replace}, {undef: :replace, replace: "?!"}, {invalid: :replace}, {invalid: :replace, undef: :replace}, {xml: :text}, {fallback: {"あ" => "A", "\u{1F600}" => "S"}}, {newline: :cr}, {cr_newline: true}, {crlf_newline: true}].each { |o|
      ["w", "w:iso-8859-1", "w:utf-16le"].each { |m|
        tt([o, m]) { File.open("z", m, **(m =~ /16/ ? {binmode: true} : {}), **o) { |f| t([o, m, :w]) { f.write(u) }; f.print "x\xff"; f.puts "q" }; p File.binread("z") } } }
    File.binwrite("y", "a\xffb\xe3\x81\n\xe3\x81\x82z\n".b)
    [{invalid: :replace}, {undef: :replace}, {invalid: :replace, undef: :replace, replace: "?"}, {xml: :text}, {fallback: {"あ" => "A"}}, {}].each { |o|
      ["r:utf-8:iso-8859-1", "r:utf-8:utf-16le", "r", "r:iso-8859-1:utf-8"].each { |m|
        tt([o, m]) { File.open("y", m, **o) { |f| p [o, m, f.gets, f.getc, f.read] } } } }
  end
end
# $_ of a method made by define_method is that of the blocks in it; Kernel.format after the program's own is gone; p writes
# before it returns; the frames of Enumerable's methods.
class A
  define_method(:run) { $_ = "method"; 1.times { $_ = "nested" }; p $_ }
end
A.new.run
def Kernel.format(*a) = [:mine, a]
p Kernel.format("%d", 1)
class << Kernel; remove_method :format; end
begin; Kernel.format("%d", 1); rescue NoMethodError => e; p e.message; end
begin; (1..3).to_h { 1 }; rescue TypeError => e; p e.backtrace.map { |l| l[/'(.*)'/, 1] }.first(3); end
b = BasicObject.new
[-> { File.open(b) }, -> { File.basename(b) }, -> { IO.popen(b) }, -> { Dir.glob(b) }, -> { $stdin.gets(b, 1) }, -> { File.open(__FILE__).seek(b) }, -> { IO.select([b]) }].each { |l| begin; l.call; rescue TypeError => e; p e.message; end }
p 1
puts "2"

# how an enumerator shows its keywords
p 1.to_enum(:x, {a: 1}), 1.to_enum(:x, 2, a: 1, "b" => 2), 1.to_enum(:x, 2, a: 1, b: "s"), 1.to_enum(:x, {}), 1.to_enum(:x, {1 => 2}), 1.to_enum(:x, {a: 1}, 3), 1.to_enum(:x, "a?": 1)

# a Delegator (a BasicObject that has `respond_to?`) is what it stands for
require "tempfile"
require "rbconfig"
require "delegate"
Tempfile.create("x") { |f| p f.class }
t = Tempfile.new("x")
File.write("/dev/null", "")
IO.copy_stream(File.open(__FILE__), t, 10)
p File.read(t.path), File.size(t), File.file?(t), IO.select(nil, [t], nil, 0)&.at(1)&.size, File.open(t) { |f| f.read(3) }, File.identical?(t, t.path)
t.close!

# text in UTF-16 and UTF-32: one byte order mark, and characters are not cut
require "tmpdir"
Dir.mktmpdir do |dir|
  $VERBOSE = nil
  f = "#{dir}/lines"
  File.write(f, "Voici la ligne une.\nQui è la linea due.\n\n\nAquí estáあ\n")
  %w[UTF-16 UTF-32 UTF-16LE].each do |e|
    p IO.readlines(f, external_encoding: "UTF-8", internal_encoding: e).map(&:b)
    p File.open(f, "r:UTF-8:#{e}") { |io| [io.getc.b, io.getc.b, io.gets("e".encode(e)).b, io.read.b.size, (io.rewind; io.read(3)), (io.rewind; io.getc.b)] }
    p File.read("/dev/null", external_encoding: "UTF-8", internal_encoding: e).b
  end
  # a copy gives what has come at once, not when its input ends
  r, w = IO.pipe
  r2, w2 = IO.pipe
  pid = spawn(RbConfig.ruby, "-e", "IO.copy_stream(STDIN, STDOUT)", in: r, out: w2, w => :close, r2 => :close)
  w.write "bar"
  p IO.select([r2], nil, nil, 30)&.size, r2.read(3)
  w.close
  Process.wait(pid)
  p $?.exitstatus
end
