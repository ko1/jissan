# encoding: utf-8
# String and its encoding (enc-1, 2026-12-24): one String.  Three encodings, seven contents
# (empty, ASCII, characters of 2 and 3 bytes, broken); SHOW=1 prints each case.
E = { u: Encoding::UTF_8, a: Encoding::US_ASCII, b: Encoding::BINARY }
C = { empty: "", ascii: "ab c", mb: "aéあ", mb2: "é", bad: "a\xffb", cut: "\xe3\x81", tail: "\x82x" }
V = E.flat_map { |en, e| C.map { |cn, c| ["#{en}_#{cn}", c.b.force_encoding(e)] } }
def sh(x)
  case x
  when String then "#{x.b.inspect}:#{x.encoding}#{x.valid_encoding? ? "" : "!"}#{x.ascii_only? ? "=" : ""}#{x.size}"
  when Array then "[" + x.map { |y| sh(y) }.join(", ") + "]"
  when Symbol then "#{x.inspect}:#{x.encoding}"
  when MatchData then "md" + sh(x.to_a)
  when Hash then "{" + x.map { |k, v| sh(k) + "=>" + sh(v) }.join(", ") + "}"
  when Encoding, true, false, nil, Integer, Float then x.inspect
  else x.class.to_s
  end
end
# A digest of what `sh` shows of every case: one line an operation.
def op(name, cases)
  h = 7
  cases.each do |c|
    r = begin
      sh(yield(*c))
    rescue StandardError, NotImplementedError => e
      "#{e.class}: #{e.message.b}"
    end
    puts "#{name} #{r}" if $show
    r.each_byte { |b| h = (h * 31 + b) & 0xffffffffffff }
  end
  puts "#{name} #{h.to_s(16)}"
end
S = V.map { |v| [v[1]] }
P = V.flat_map { |v| V.map { |w| [v[1], w[1]] } }
$show = ENV["SHOW"]
op("s.size", S) { |s| s.size }
op("s.bytesize", S) { |s| s.bytesize }
op("s.inspect", S) { |s| s.inspect }
op("s.dump", S) { |s| s.dump }
op("s.chars", S) { |s| s.chars }
op("s.each_char.to_a", S) { |s| s.each_char.to_a }
op("s.bytes", S) { |s| s.bytes }
op("s.codepoints", S) { |s| s.codepoints }
op("s.each_codepoint.to_a", S) { |s| s.each_codepoint.to_a }
op("s.reverse", S) { |s| s.reverse }
op("s.upcase", S) { |s| s.upcase }
op("s.downcase", S) { |s| s.downcase }
op("s.capitalize", S) { |s| s.capitalize }
op("s.swapcase", S) { |s| s.swapcase }
op("s.upcase(:ascii)", S) { |s| s.upcase(:ascii) }
op("s.dup.upcase!", S) { |s| s.dup.upcase! }
op("s.succ", S) { |s| s.succ }
op("s.dup.succ!", S) { |s| s.dup.succ! }
op("s.chop", S) { |s| s.chop }
op("s.chomp", S) { |s| s.chomp }
op("s.chomp(\"b\")", S) { |s| s.chomp("b") }
op("s.strip", S) { |s| s.strip }
op("s.lstrip", S) { |s| s.lstrip }
op("s.rstrip", S) { |s| s.rstrip }
op("s.dup.strip!", S) { |s| s.dup.strip! }
op("s.split", S) { |s| s.split }
op("s.split(\"\")", S) { |s| s.split("") }
op("s.split(//)", S) { |s| s.split(//) }
op("s.split(/b/)", S) { |s| s.split(/b/) }
op("s.lines", S) { |s| s.lines }
op("s.lines(\"b\")", S) { |s| s.lines("b") }
op("s.b", S) { |s| s.b }
op("s.dup", S) { |s| s.dup }
op("+s", S) { |s| +s }
op("-s", S) { |s| -s }
op("s.to_s", S) { |s| s.to_s }
op("s.to_str", S) { |s| s.to_str }
op("s.to_sym", S) { |s| s.to_sym }
op("s.to_i", S) { |s| s.to_i }
op("s.to_f", S) { |s| s.to_f }
op("s.hex", S) { |s| s.hex }
op("s.oct", S) { |s| s.oct }
op("s.ord", S) { |s| s.ord }
op("s.chr", S) { |s| s.chr }
op("s.encoding", S) { |s| s.encoding }
op("s.valid_encoding?", S) { |s| s.valid_encoding? }
op("s.ascii_only?", S) { |s| s.ascii_only? }
op("s.scrub", S) { |s| s.scrub }
op("s.scrub(\"?\")", S) { |s| s.scrub("?") }
op("s.scrub { |x| \"<\#{x.bytes.join(\",\")}>\" }", S) { |s| s.scrub { |x| "<#{x.bytes.join(",")}>" } }
op("s * 2", S) { |s| s * 2 }
op("s * 0", S) { |s| s * 0 }
op("s[0]", S) { |s| s[0] }
op("s[1]", S) { |s| s[1] }
op("s[-1]", S) { |s| s[-1] }
op("s[1, 2]", S) { |s| s[1, 2] }
op("s[0, 0]", S) { |s| s[0, 0] }
op("s[1..]", S) { |s| s[1..] }
op("s[-2..]", S) { |s| s[-2..] }
op("s[10]", S) { |s| s[10] }
op("s.slice(0, 2)", S) { |s| s.slice(0, 2) }
op("s.byteslice(1)", S) { |s| s.byteslice(1) }
op("s.byteslice(0, 2)", S) { |s| s.byteslice(0, 2) }
op("s.byteslice(1..)", S) { |s| s.byteslice(1..) }
op("s.byteslice(0..)", S) { |s| s.byteslice(0..) }
op("s.getbyte(0)", S) { |s| s.getbyte(0) }
op("s.getbyte(-1)", S) { |s| s.getbyte(-1) }
op("s.dup.tap { |x| x.setbyte(0, 0xe3) unless x.empty? }", S) { |s| s.dup.tap { |x| x.setbyte(0, 0xe3) unless x.empty? } }
op("s.sum", S) { |s| s.sum }
op("s.hash == s.b.hash", S) { |s| s.hash == s.b.hash }
op("s.hash == s.dup.hash", S) { |s| s.hash == s.dup.hash }
op("{ s => 1 }[s.b]", S) { |s| { s => 1 }[s.b] }
op("{ s => 1 }[s.dup]", S) { |s| { s => 1 }[s.dup] }
op("s == s.b", S) { |s| s == s.b }
op("s.eql?(s.b)", S) { |s| s.eql?(s.b) }
op("s <=> s.b", S) { |s| s <=> s.b }
op("s.ljust(8)", S) { |s| s.ljust(8) }
op("s.rjust(8, \"é\")", S) { |s| s.rjust(8, "é") }
op("s.center(8, \"xy\")", S) { |s| s.center(8, "xy") }
op("s.squeeze", S) { |s| s.squeeze }
op("s.tr(\"a\", \"b\")", S) { |s| s.tr("a", "b") }
op("s.tr(\"a\", \"é\")", S) { |s| s.tr("a", "é") }
op("s.tr(\"é\", \"e\")", S) { |s| s.tr("é", "e") }
op("s.tr(\"^a\", \"x\")", S) { |s| s.tr("^a", "x") }
op("s.tr(\"a-z\", \"A-Z\")", S) { |s| s.tr("a-z", "A-Z") }
op("s.tr_s(\"ab\", \"x\")", S) { |s| s.tr_s("ab", "x") }
op("s.delete(\"a\")", S) { |s| s.delete("a") }
op("s.delete(\"^a\")", S) { |s| s.delete("^a") }
op("s.delete(\"é\")", S) { |s| s.delete("é") }
op("s.count(\"a\")", S) { |s| s.count("a") }
op("s.count(\"a-c\")", S) { |s| s.count("a-c") }
op("s.count(\"é\")", S) { |s| s.count("é") }
op("s.dup.clear", S) { |s| s.dup.clear }
op("s.dup.insert(1, \"Z\")", S) { |s| s.dup.insert(1, "Z") }
op("s.dup.insert(-1, \"é\")", S) { |s| s.dup.insert(-1, "é") }
op("s.dup.tap { |x| x[0] = \"é\" }", S) { |s| s.dup.tap { |x| x[0] = "é" } }
op("s.dup.tap { |x| x[0, 1] = \"\" }", S) { |s| s.dup.tap { |x| x[0, 1] = "" } }
op("s.dup.tap { |x| x[-1] = \"z\" }", S) { |s| s.dup.tap { |x| x[-1] = "z" } }
op("s.dup.prepend(\"é\")", S) { |s| s.dup.prepend("é") }
op("s.dup << 65", S) { |s| s.dup << 65 }
op("s.dup << 233", S) { |s| s.dup << 233 }
op("s.dup << 0x3042", S) { |s| s.dup << 0x3042 }
