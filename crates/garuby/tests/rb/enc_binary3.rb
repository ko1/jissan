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
op("[x, y].min", P) { |x, y| [x, y].min }
op("(x..y).cover?(x)", P) { |x, y| (x..y).cover?(x) }
op("x.to_sym == y.to_sym", P) { |x, y| x.to_sym == y.to_sym }
op("x.encode(y.encoding)", P) { |x, y| x.encode(y.encoding) }
op("x.dup.force_encoding(y.encoding)", P) { |x, y| x.dup.force_encoding(y.encoding) }
op("x.dup.bytesplice(0, 1, y)", P) { |x, y| x.dup.bytesplice(0, 1, y) }
op("[x, y].inspect", P) { |x, y| [x, y].inspect }
op("{ x => y }.inspect", P) { |x, y| { x => y }.inspect }
op("x.scrub(y)", P) { |x, y| x.scrub(y) }
op("x.slice(0, 1) + y", P) { |x, y| x.slice(0, 1) + y }
op("x + y == y + x", P) { |x, y| x + y == y + x }
op("x.byterindex(y)", P) { |x, y| x.byterindex(y) }
op("x.upto(y).first(3)", P) { |x, y| x.upto(y).first(3) }
op("(x..y).first(2)", P) { |x, y| (x..y).first(2) }
op("x.dup.append_as_bytes(y)", P) { |x, y| x.dup.append_as_bytes(y) }
op("x.sub(/b/, y)", P) { |x, y| x.sub(/b/, y) }
op("x.sub(\"b\") { y }", P) { |x, y| x.sub("b") { y } }
op("[x].pack(\"a*\") + y", P) { |x, y| [x].pack("a*") + y }
op("x % [y]", P) { |x, y| x % [y] }
op("[x, [y]].join", P) { |x, y| [x, [y]].join }
op("x.encode(y.encoding, invalid: :replace, undef: :replace)", P) { |x, y| x.encode(y.encoding, invalid: :replace, undef: :replace) }
op("x[0, 1].eql?(y[0, 1])", P) { |x, y| x[0, 1].eql?(y[0, 1]) }
op("x.dup.tap { |z| z[/a/] = y }", P) { |x, y| x.dup.tap { |z| z[/a/] = y } }
op("x.dup.tap { |z| z[\"b\"] = y }", P) { |x, y| x.dup.tap { |z| z["b"] = y } }
op("case x when y then 1 else 2 end", P) { |x, y| case x when y then 1 else 2 end }
