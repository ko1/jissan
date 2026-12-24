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
op("x + y", P) { |x, y| x + y }
op("x.dup << y", P) { |x, y| x.dup << y }
op("x.dup.concat(y, y)", P) { |x, y| x.dup.concat(y, y) }
op("x == y", P) { |x, y| x == y }
op("x.eql?(y)", P) { |x, y| x.eql?(y) }
op("x <=> y", P) { |x, y| x <=> y }
op("x === y", P) { |x, y| x === y }
op("x.hash == y.hash", P) { |x, y| x.hash == y.hash }
op("{ x => 1 }.key?(y)", P) { |x, y| { x => 1 }.key?(y) }
op("[x, y].uniq.size", P) { |x, y| [x, y].uniq.size }
op("[x, y].join", P) { |x, y| [x, y].join }
op("[x, y].join(y)", P) { |x, y| [x, y].join(y) }
op("\"\#{x}\#{y}\"", P) { |x, y| "#{x}#{y}" }
op("\"\#{x}-\#{y}\"", P) { |x, y| "#{x}-#{y}" }
op("\"%s%s\" % [x, y]", P) { |x, y| "%s%s" % [x, y] }
op("x.include?(y)", P) { |x, y| x.include?(y) }
op("x.index(y)", P) { |x, y| x.index(y) }
op("x.rindex(y)", P) { |x, y| x.rindex(y) }
op("x.byteindex(y)", P) { |x, y| x.byteindex(y) }
op("x.start_with?(y)", P) { |x, y| x.start_with?(y) }
op("x.end_with?(y)", P) { |x, y| x.end_with?(y) }
op("x.split(y)", P) { |x, y| x.split(y) }
op("x.partition(y)", P) { |x, y| x.partition(y) }
op("x.rpartition(y)", P) { |x, y| x.rpartition(y) }
op("x.sub(y, \"-\")", P) { |x, y| x.sub(y, "-") }
op("x.sub(\"b\", y)", P) { |x, y| x.sub("b", y) }
op("x.gsub(y, \"-\")", P) { |x, y| x.gsub(y, "-") }
op("x.gsub(/b/, y)", P) { |x, y| x.gsub(/b/, y) }
