# encoding: utf-8
# String and its encoding (enc-1, 2026-12-24): two Strings.  Three encodings, seven contents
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
op("x.gsub(/b/) { y }", P) { |x, y| x.gsub(/b/) { y } }
op("x.gsub(\"b\", \"b\" => y)", P) { |x, y| x.gsub("b", "b" => y) }
op("x.sub(/a/, \"\\\\0\#{y}\")", P) { |x, y| x.sub(/a/, "\\0#{y}") }
op("x.scan(y)", P) { |x, y| x.scan(y) }
op("x.count(y)", P) { |x, y| x.count(y) }
op("x.delete(y)", P) { |x, y| x.delete(y) }
op("x.squeeze(y)", P) { |x, y| x.squeeze(y) }
op("x.tr(y, \"z\")", P) { |x, y| x.tr(y, "z") }
op("x.tr(\"a\", y)", P) { |x, y| x.tr("a", y) }
op("x.tr_s(y, \"z\")", P) { |x, y| x.tr_s(y, "z") }
op("x.ljust(9, y)", P) { |x, y| x.ljust(9, y) }
op("x.center(9, y)", P) { |x, y| x.center(9, y) }
op("x.chomp(y)", P) { |x, y| x.chomp(y) }
op("x.delete_prefix(y)", P) { |x, y| x.delete_prefix(y) }
op("x.delete_suffix(y)", P) { |x, y| x.delete_suffix(y) }
op("x.casecmp(y)", P) { |x, y| x.casecmp(y) }
op("x.casecmp?(y)", P) { |x, y| x.casecmp?(y) }
op("x.dup.replace(y)", P) { |x, y| x.dup.replace(y) }
op("x.dup.insert(1, y)", P) { |x, y| x.dup.insert(1, y) }
op("x.dup.prepend(y)", P) { |x, y| x.dup.prepend(y) }
op("x.dup.tap { |z| z[0] = y }", P) { |x, y| x.dup.tap { |z| z[0] = y } }
op("x.dup.tap { |z| z[0, 0] = y }", P) { |x, y| x.dup.tap { |z| z[0, 0] = y } }
op("x[y]", P) { |x, y| x[y] }
op("x =~ Regexp.new(y)", P) { |x, y| x =~ Regexp.new(y) }
op("x.match?(y)", P) { |x, y| x.match?(y) }
op("Encoding.compatible?(x, y)", P) { |x, y| Encoding.compatible?(x, y) }
op("[x, y].max", P) { |x, y| [x, y].max }
op("[x, y].sort", P) { |x, y| [x, y].sort }
