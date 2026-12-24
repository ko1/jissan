p defined?(StringIO)
p require("stringio")
p require("stringio")
io = StringIO.new
io << "ab" << 1
io.write("cd", :e)
io.print("x", "y")
io.puts("l1", ["l2", ["l3"]], 4)
io.puts
io.printf("%03d|", 7)
io.putc("zq")
io.putc(65)
p io.string, io.pos, io.size
io.rewind
p io.read(3), io.read(2), io.getc, io.getbyte
p io.gets, io.lineno
p io.eof?
p io.read
p io.read, io.read(1), io.read(0)
p io.eof?
s = StringIO.new("a\nbb\n\nccc")
p s.gets, s.gets(chomp: true), s.gets, s.gets, s.gets
s.rewind
p s.each_line.to_a
s.rewind
p s.readlines(chomp: true)
s.rewind
p s.gets(nil), s.gets(nil)
s.rewind
p s.gets(2), s.gets("b"), s.gets("")
# gets("") (paragraph mode) is in t/hand/garuby_stringio_paragraph_1224.rb: garuby keeps one "\n" too many
s = StringIO.new("héllo")
p s.each_char.to_a, s.pos
s.rewind
p s.each_byte.first(3)
s.pos = 1
p s.getc, s.pos
s.seek(-2, 2)
p s.read
s = StringIO.new("abc")
s.seek(1)
s.write("ZZZZ")
p s.string
s.truncate(2)
p s.string
s = StringIO.new(+"hello")
s.ungetc("X")
p s.string, s.pos
s.read(2)
s.ungetc("Y")
p s.string, s.read
a = StringIO.new(+"abc", "a")
a.write("d")
p a.string
w = StringIO.new(+"abc", "w")
p w.string
r = StringIO.new("abc", "r")
begin; r.write("x"); rescue IOError => e; p e.message; end
c = StringIO.new("abc")
c.close_read
begin; c.read; rescue IOError => e; p e.message; end
p c.closed_read?, c.closed?
c.close
p c.closed?
begin; StringIO.new("").readline; rescue EOFError => e; p e.message; end
p StringIO.new("a\nb").each_line(chomp: true).to_a
p StringIO.open("q") { |i| i.read }
p StringIO.new("xyz").tap { |i| i.string = "new" }.read
p StringIO.new("a").tty?, StringIO.new("a").sync

# capture through $stdout / $stderr
old = $stdout
$stdout = StringIO.new
puts "out", 1
print "pr", "int"
p :sym, "s"
$stdout.puts "direct"
r = $stdout.string
$stdout = old
p r
olde = $stderr
$stderr = StringIO.new
warn "w1"
x = $stderr.string
$stderr = olde
p x
$stdin = StringIO.new("in1\nin2\n")
p $stdin.gets, $stdin.read
