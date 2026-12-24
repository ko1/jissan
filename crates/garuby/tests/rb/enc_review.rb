# What two readers of the first version found (docs/bug-ledger.md): marks that were wrong, and
# conversions that change the receiver
def show(x) = x.is_a?(String) ? [x.b, x.encoding.to_s, x.valid_encoding?, x.size].inspect : x.is_a?(Array) ? "[" + x.map { |y| show(y) }.join(", ") + "]" : x.inspect
def t(name)
  r = yield
  puts "#{name}: #{show(r)}"
rescue Exception => e
  puts "#{name}: #{e.class}: #{e.message.b.gsub(/0x\h+/n, "0x")}"
end
class Conv
  def initialize(v, &b) = (@v, @b = v, b)
  def to_int = (@b.call; @v)
  def to_str = (@b.call; @v)
end
def u16(s) = s.encode("UTF-16LE")

# a broken separator cuts in a character
t("lines") { "あい".lines("\xE3").map(&:b) }
t("lines upcase") { "あい".lines("\xE3")[0].upcase }
t("lines downcase") { "あい".lines("\xE3")[1].downcase }
t("each_line") { a = []; "あい".each_line("\x81") { |x| a << (x.upcase rescue $!.message) }; a }
t("lines ok") { "あい,う".lines(",").map(&:valid_encoding?) }

# two broken halves
t("join") { a, b = +"\xE3", "\x81\x82"; a.valid_encoding?; b.valid_encoding?; [a + b, "#{a}#{b}", [a, b].join, a.dup << b, a * 1 + b] }
t("half") { a, b = +"é\xE3", "\x81"; a.valid_encoding?; b.valid_encoding?; a << b; r = [a.valid_encoding?]; a << "\x82"; r << a.valid_encoding? << a.size }

# integers appended
t("ltlt") { ["é", "a", ""].map { |s| s = s.dup; s << 0x3042 << 97; s } }
t("ltlt bin") { ["\xff".b, "a".b, "".b].map { |s| s = s.dup; s << 200 << 97; s } }
t("ltlt us") { ["a", "\xff"].map { |s| s = s.dup.force_encoding("US-ASCII"); s << 97 << 200 << 97; s } }
t("ltlt broken") { s = +"\xE3"; s.valid_encoding?; s << 0x81; s }

# splices
t("aset") { s = +"éa"; s.size; s[1] = "\xff"; a = s.dup; s[1] = "b"; [a, s] }
t("aset2") { s = "\xff".b; s.size; s[0] = "a"; [s, s.ascii_only?] }
t("insert") { s = +"é"; s.size; s.insert(-1, "\xE3").insert(-1, "\x81\x82"); s }
t("setbyte") { s = +"abc"; s.ascii_only?; s.setbyte(1, 0xff); a = s.dup; s.setbyte(1, 0x42); [a, s, s.ascii_only?] }
t("setbyte é") { s = +"é"; s.size; s.setbyte(1, 0x41); a = s.dup; s.setbyte(0, 0x41); [a, s] }

# a conversion that changes the receiver
t("bytesplice") { s = +"abcdefgh"; s.bytesplice(4, 4, "xyz", Conv.new(0) { s.clear }, 2) }
t("bytesplice 2") { s = +"abcdefgh"; s.bytesplice(4, 4, "xyz", 0, Conv.new(2) { s.replace("abcdé") }) }
t("bytesplice 3") { s = +"abcdefgh"; s.bytesplice(0, 1, "xyz", 1, 9) }
t("bytesplice 4") { s = +"é"; s.bytesplice(1, 1, "x") }
t("bytesplice 5") { s = +"abc"; [s.bytesplice(-2..-1, "é"), s.bytesplice(0..0, "あい", 0..2), s.bytesplice(1, 3, s, 0, 1)] }
t("bytesplice 6") { "a".dup.bytesplice(1, 2, "é", 0..1) }
t("setbyte to_int") { s = +"abc"; s.setbyte(2, Conv.new(65) { s.clear }) }
t("setbyte frozen") { s = +"abc"; s.setbyte(2, Conv.new(65) { s.freeze }) }
t("setbyte ret") { s = +"abc"; [s.setbyte(-1, 0x141), s, (s.setbyte("1", 2) rescue $!.class), (s.setbyte(3, 2) rescue $!.class)] }

# a backreference without case, by characters
t("backref") { "�\u{1f600}x"[/(.)\1/i] }
t("backref 2") { ["éÉx"[/(é)\1/i], "xXa"[/(x)\1/i], "xYa"[/(x)\1/i], "ab"[/(b)\1/i]] }

# names
t("names") do
  o = Object.new
  def o.é = 1
  n, w = "é".b, "\xff"
  [o.é, (o.send(n) rescue $!.class), o.respond_to?(n), (o.send(w) rescue $!), (o.respond_to?(w) rescue $!), (Object.const_get("É".b) rescue $!.class), (o.instance_variable_get("@" + w) rescue $!)]
end
t("names 2") { c = Class.new { def é = 1 }; [c.method_defined?("é"), c.method_defined?("é".b), c.instance_methods(false)] }
t("symbol") { ["".encode("UTF-16LE").to_sym.equal?(:""), :é.casecmp("é".b.to_sym), :É.casecmp?(:é), :a.casecmp("a")] }

# keys
t("empty key") { [{ "" => 1 }[u16("")], { u16("") => 1 }[""], "".hash == u16("").hash, ["", u16("")].uniq.size] }
t("empty key 2") { h = {}; 20.times { |i| h[i.to_s] = i }; h[""] = :e; [h[u16("")], h["".b]] }
t("regexp key") { a, b = %w[EUC-JP ISO-8859-1].map { |e| Regexp.new("\xA4\xA2".dup.force_encoding(e)) }; [a == b, { a => 1 }[b], { a => 1 }[Regexp.new(a)]] }
t("env") { ENV["Xé"] = "é"; [ENV["Xé".b], ENV.key?("Xé".b)] }

# an inspect of another encoding in a message
class Ins
  def initialize(s) = @s = s
  def inspect = @s
end
["\xE9".b, "\xE9".dup.force_encoding("ISO-8859-1"), "é\"\\"].each do |s|
  x = Ins.new(s)
  t("p") { ["é%p" % [x], "%.2p|" % [x], "%6p|" % [x]] }
  t("pattern") { x => Integer }
  t("pattern 2") { ["é", x] => [Integer, 1] }
  t("pattern 3") { { a: x } => { b: Integer } }
  t("fetch") { { 1 => 2 }.fetch(x) }
end

# a character that the VALID mark calls not ASCII only
t("empty =~ /n") { ["é"[0, 0] =~ /\xff/n, ("é" * 0) =~ /\xff/n, "éa"[1..] =~ /[a\xff]/n] }

# nested interpolations
u, b, n = "é".dup.force_encoding("US-ASCII"), "é".b, 0
l = [u, "é", b, "a"]
l.product(l, l) do |x, y, z|
  n += 1
  t(n) { "#{x}#{"#{y}#{z}"}" }
  t(n) { "#{"#{x}#{y}"}#{z}" }
  t(n) { "#{x}#{"#{y}é"}#{z}" }
  t(n) { "#{x}#{"é#{y}"}#{z}" }
  t(n) { "#{x}" "#{y}#{z}" }
  t(n) { "#{"#{"#{x}"}"}#{"#{"#{y}"}#{z}"}" }
end

# the pieces of a regexp have no method of their own
t("Regexp.new") { [(Regexp.new([1], 64) rescue $!.class), (Regexp.new(["a"], 64) rescue $!.class), Regexp.new("a", 64).options] }
