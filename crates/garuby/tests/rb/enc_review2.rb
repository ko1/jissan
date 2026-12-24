# What the random sequences of the second reader found (docs/bug-ledger.md)
def show(x) = x.is_a?(String) ? [x.b, x.encoding.to_s, x.valid_encoding?, x.size].inspect : x.is_a?(Array) ? "[" + x.map { |y| show(y) }.join(", ") + "]" : x.inspect
def t(name)
  r = yield
  puts "#{name}: #{show(r)}"
rescue Exception => e
  puts "#{name}: #{e.class}: #{e.message.b}"
end
def u16(s) = s.encode("UTF-16LE")

# an ASCII piece of a text that is not, and a Regexp of another encoding
t("ascii part") { ["é a".split[1] =~ /\xFF/n, "é=a b".split("=")[1].gsub(/[\x80-\xff ]/n) { "_" }, "\xffa".b.lines[0].split("\xff".b)[1].match?(/é|a/), "\xff,ab".b.split(",")[1] =~ /é|a/] }
t("no warning") do
  require "stringio"
  err, $stderr, v, $VERBOSE = $stderr, StringIO.new, $VERBOSE, true
  begin
    r = ["é a".split[1] =~ /a/n, "é"[0, 0] =~ /a/n, "éa"[1..].match?(/a/n)]
    r << $stderr.string
  ensure
    $stderr, $VERBOSE = err, v
  end
end

# a prefix ends where a whole character does
t("prefix") { ["a\x81", "あ\x81", "\xE3\x81\xE3x", "\x80\x80", "あ"].product(["a", "あ", "\xE3", "\x80", "\xE3\x81"]).map { |s, p| [s.start_with?(p), s.end_with?(p), s.delete_prefix(p).b, s.delete_suffix(p).b] } }

# numbers of a broken text, and of a wide one
["12\xff", "\xff1", "1\0", "12", " 0x1f ", "1_2"].each do |s|
  t("Integer") { Integer(s, exception: false) }
  t("Integer 16") { Integer(s, 16, exception: false) }
  t("Float") { Float(s, exception: false) }
  t("Rational") { Rational(s, exception: false) }
  t("Complex") { Complex(s, exception: false) }
  t("to") { [s.to_i, s.to_f, s.hex, s.oct, s.to_r, s.to_c] }
end
t("message") { Integer("12\xff") }
t("message c") { Complex("1\xff") }
%i[to_i to_f to_r to_c hex oct].each { |m| t(m) { u16("10").send(m) } }
%i[Integer Float Rational Complex].each { |m| t(m) { send(m, u16("10")) } }
t("hex") { ["\0b".hex, " 0xb".hex, "\v-b".hex, "\0 7".oct, " 07".oct] }

# a UTF-16 piece in a format
t("format") { u = u16("ab"); u.valid_encoding?; x = "%s|" % u; [x.valid_encoding?, (x.upcase rescue $!.class)] }
t("format %d") { u = u16("ab"); u.valid_encoding?; x = "%s%d" % [u, 1]; x.valid_encoding? }
t("format %.1s") { ["%.1s" % "aé".b, "%.1s" % "é", "é%.1s" % "a".b, ("é%.1s" % "a\xff".b rescue $!.class), "%.0s" % "é".b] }

# not of Unicode: the characters
t("clusters") { ["\r\n\xff".b.grapheme_clusters, "\r\n".dup.force_encoding("US-ASCII").grapheme_clusters, "\r\né".grapheme_clusters] }

# what is wrong with the encodings comes before the index
t("aset") { x = +"é"; [(x[5] = "é".b rescue $!.class), (x[5, 1] = "é".b rescue $!.class), (x[5] = "a" rescue $!.class), (x.insert(5, "é".b) rescue $!.class), (x[5..] = "é".b rescue $!.class)] }
t("bytesplice") { x = +"ab"; [(x.bytesplice(0, 1, "é".b, 0, 0) rescue $!.class), x.bytesplice(0, 1, "é", 0, 0), x.encoding.to_s, (+"é").bytesplice(0, 2, "é".b, 0, 0)] }
t("lines wide") { ["\x0a\x00\x0a\x00\x61", "\x61", "\x0a\x00\x00"].map { |s| s.dup.force_encoding("UTF-16LE").lines("") + s.dup.force_encoding("UTF-32BE").lines("") } }

# a write to a StringIO of a text that cannot be converted, and a read at the end
t("StringIO") { io = StringIO.new("a".dup.force_encoding("US-ASCII")); io.read; io.write("é"); io.string }
t("StringIO 2") { StringIO.new(+"é").write("\x61".dup.force_encoding("UTF-16LE")) }
t("StringIO 3") { io = StringIO.new("é".encode("ISO-8859-1")); io.read; io.write("\xF0".dup.force_encoding("US-ASCII")); io.write("é"); io.string }
t("StringIO 4") { b = "zz".b; [StringIO.new("").read(1, b), b] }

# the option x of a group, and what is a comment
def re(s, *o) = (Regexp.new(s, *o).source.b rescue $!.message.b)
t("x") { [re('(?=(?-x)a #b) c', 2), re('(?=(?-x)a #b)', 2), re("(?=(?-x)a #b)\n(?=c)", 3), re('(?x: a # é)' + "\n )é"), re("(?<n>a # (\n)(?=b)(?-x)#(c", 2), re("[[:space:]#é]", 2), re("a#(\n(b)", 2), re("(?x-i:a #) \n)#(", 0)] }
t("x match") { ["a #b c" =~ /(?=(?-x)a #b)a/x, "#" =~ /[[:space:]#é]/x, "a#b" =~ /[[:space:]a]\#b/x] }

# GB18030 and EUC-TW: a character of 4 bytes takes all the 32 bits of a codepoint
g, w = "\x81\x30\x81\x30".dup.force_encoding("GB18030"), "\x8E\xA2\xA1\xA1".dup.force_encoding("EUC-TW")
[g, w].each do |c|
  t("4 bytes") { [c.ord, c.codepoints, c.inspect.b, (c + "a").scan(/./), (c + "a").tr("a", "b"), (c * 2).squeeze, (" " + c + " ").strip, (c + " a").split, Regexp.escape(c), c.ord.chr(c.encoding), c.dump, (c + "a").sub(/./, "")] }
  t("slice!") { s = c.dup; s.valid_encoding?; x = s.slice!(/./); GC.start; [x, s] }
  t("another") { d = c.b.tap { |x| x.setbyte(0, c.getbyte(0) + 1) if c.encoding == g.encoding; x.setbyte(3, x.getbyte(3) + 1) }.force_encoding(c.encoding); [c =~ Regexp.new(d), d =~ Regexp.new(d), c =~ Regexp.new(c)] }
end

# match?(re, 0) and the ends of the String
t("match? at") { [0, 1, 2, 3, -1, -2, -3].map { |i| ["éa".match?(/./, i), "éa".match?(//, i), "aé".match(/\z/, i)&.begin(0)] } }
t("chomp of a newline") { [u16("a\r\n").chomp(u16("\n")), u16("a\r").chomp(u16("\n")), u16("a\r\nb\n").lines(chomp: true), u16("a\r\nb\n").lines(u16("\n"), chomp: true)] }
require "strscan"
t("scan of a broken text") { s = StringScanner.new("é\xFFa"); [s.getch, s.getch, (s.scan(/a/) rescue $!.class)] }
t("count") { ["0".count("X-Y\xff"), "0".count("b-a")] }
t("count 2") { "0".count("b-a\xff") }
t("prefix 2") { [["\xE3\x81", "\xE3"], ["\xE3\x81a", "\xE3"], ["é\xF0\x9F\x98", "é\xF0"], ["\xF0\x9F", "\xF0"], ["\xF0\x9F\x98x", "\xF0\x9F"]].map { |s, p| [s.start_with?(p), s.delete_prefix(p).b] } }

# the text at the start of an inner interpolation is apart from the one before it
u, e = "é".dup.force_encoding("US-ASCII"), "é"
[u, e, "é".b, "a"].each do |x|
  t("inner") { "#{u}-#{"é#{x}"}" }
  t("inner") { "#{u}-#{"#{""}é#{x}"}" }
  t("inner") { "#{u}#{"é#{x}"}" }
  t("inner") { "#{u}#{""}#{"é#{x}"}" }
  t("inner") { "#{u}-#{"é"}#{x}" }
  t("inner") { "#{u}-" "é#{x}" }
  t("inner") { "#{"#{x}-#{u}"}-#{"#{"é"}-#{x}"}" }
  t("inner") { "#{u}-#{"a#{x}é"}" }
end
