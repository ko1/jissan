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
op("s.dup.concat(\"x\", \"é\")", S) { |s| s.dup.concat("x", "é") }
op("s =~ /a/", S) { |s| s =~ /a/ }
op("s =~ /./", S) { |s| s =~ /./ }
op("s =~ /é/", S) { |s| s =~ /é/ }
op("s.match(/(.)(.)/)", S) { |s| s.match(/(.)(.)/) }
op("s.match?(/\\w/)", S) { |s| s.match?(/\w/) }
op("s.scan(/./)", S) { |s| s.scan(/./) }
op("s.scan(\"a\")", S) { |s| s.scan("a") }
op("s.sub(\"a\", \"Q\")", S) { |s| s.sub("a", "Q") }
op("s.sub(/a/, \"é\")", S) { |s| s.sub(/a/, "é") }
op("s.gsub(/./, \"é\")", S) { |s| s.gsub(/./, "é") }
op("s.gsub(/a/) { |x| x * 2 }", S) { |s| s.gsub(/a/) { |x| x * 2 } }
op("s.gsub(\"a\", \"a\" => \"é\")", S) { |s| s.gsub("a", "a" => "é") }
op("s.gsub(/(.)/, '<\\1>')", S) { |s| s.gsub(/(.)/, '<\1>') }
op("s.index(\"b\")", S) { |s| s.index("b") }
op("s.index(\"é\")", S) { |s| s.index("é") }
op("s.rindex(\"b\")", S) { |s| s.rindex("b") }
op("s.byteindex(\"b\")", S) { |s| s.byteindex("b") }
op("s.partition(\"b\")", S) { |s| s.partition("b") }
op("s.rpartition(\"b\")", S) { |s| s.rpartition("b") }
op("s.partition(/b/)", S) { |s| s.partition(/b/) }
op("s.start_with?(\"a\")", S) { |s| s.start_with?("a") }
op("s.start_with?(/a/)", S) { |s| s.start_with?(/a/) }
op("s.end_with?(\"b\")", S) { |s| s.end_with?("b") }
op("s.end_with?(\"\\x81\")", S) { |s| s.end_with?("\x81") }
op("s.delete_prefix(\"a\")", S) { |s| s.delete_prefix("a") }
op("s.delete_suffix(\"b\")", S) { |s| s.delete_suffix("b") }
op("s.casecmp(\"AB C\")", S) { |s| s.casecmp("AB C") }
op("s.casecmp?(\"AB C\")", S) { |s| s.casecmp?("AB C") }
op("s.include?(\"b\")", S) { |s| s.include?("b") }
op("s.encode(\"UTF-8\")", S) { |s| s.encode("UTF-8") }
op("s.encode(\"US-ASCII\")", S) { |s| s.encode("US-ASCII") }
op("s.encode(\"BINARY\")", S) { |s| s.encode("BINARY") }
op("s.encode(\"UTF-8\", invalid: :replace, undef: :replace)", S) { |s| s.encode("UTF-8", invalid: :replace, undef: :replace) }
op("s.encode(\"US-ASCII\", invalid: :replace, undef: :replace, replace: \"*\")", S) { |s| s.encode("US-ASCII", invalid: :replace, undef: :replace, replace: "*") }
op("s.encode(\"UTF-8\", \"BINARY\", invalid: :replace, undef: :replace)", S) { |s| s.encode("UTF-8", "BINARY", invalid: :replace, undef: :replace) }
op("s.encode(\"US-ASCII\", fallback: ->(c) { \"?\" })", S) { |s| s.encode("US-ASCII", fallback: ->(c) { "?" }) }
op("s.encode(\"US-ASCII\", xml: :text)", S) { |s| s.encode("US-ASCII", xml: :text) }
op("s.dup.force_encoding(\"UTF-8\")", S) { |s| s.dup.force_encoding("UTF-8") }
op("s.unpack(\"U*\")", S) { |s| s.unpack("U*") }
op("s.unpack(\"C*\")", S) { |s| s.unpack("C*") }
op("s.unpack1(\"a*\")", S) { |s| s.unpack1("a*") }
op("[s].pack(\"a4\")", S) { |s| [s].pack("a4") }
op("[s].pack(\"A4\")", S) { |s| [s].pack("A4") }
op("[s].pack(\"m\")", S) { |s| [s].pack("m") }
op("[s].join", S) { |s| [s].join }
op("[s, 1].join(\"-\")", S) { |s| [s, 1].join("-") }
op("[1, s].join", S) { |s| [1, s].join }
op("[s].inspect", S) { |s| [s].inspect }
op("{ s => s }.inspect", S) { |s| { s => s }.inspect }
op("\"%s\" % s", S) { |s| "%s" % s }
op("\"%5s|\" % s", S) { |s| "%5s|" % s }
op("\"%.2s\" % s", S) { |s| "%.2s" % s }
op("\"%p\" % [s]", S) { |s| "%p" % [s] }
op("\"%c\" % s rescue \"none\"", S) { |s| "%c" % s rescue "none" }
op("\"\#{s}\"", S) { |s| "#{s}" }
op("\"\#{s}é\"", S) { |s| "#{s}é" }
op("\"é\#{s}\"", S) { |s| "é#{s}" }
op("\"a\#{s}b\"", S) { |s| "a#{s}b" }
op("\"\#{1}\#{s}\"", S) { |s| "#{1}#{s}" }
op(":\"\#{s}\"", S) { |s| :"#{s}" }
op(":\"a\#{s}\"", S) { |s| :"a#{s}" }
op("/\#{s}/.encoding", S) { |s| /#{s}/.encoding }
op("Regexp.new(s)", S) { |s| Regexp.new(s) }
op("Regexp.new(s).inspect", S) { |s| Regexp.new(s).inspect }
op("Regexp.escape(s)", S) { |s| Regexp.escape(s) }
op("s.upto(s).to_a", S) { |s| s.upto(s).to_a }
op("s.sub(/\\z/, \"é\")", S) { |s| s.sub(/\z/, "é") }
op("s.dup.bytesplice(0, 1, \"z\")", S) { |s| s.dup.bytesplice(0, 1, "z") }
op("s.dup.append_as_bytes(\"é\", 200)", S) { |s| s.dup.append_as_bytes("é", 200) }
op("s.undump", S) { |s| s.undump }
op("RuntimeError.new(s).message", S) { |s| RuntimeError.new(s).message }
op("s.to_sym.to_proc.class", S) { |s| s.to_sym.to_proc.class }
op("Integer(s)", S) { |s| Integer(s) }
op("Float(s)", S) { |s| Float(s) }
op("case s when \"ab c\" then 1 when \"aéあ\" then 2 else 3 end", S) { |s| case s when "ab c" then 1 when "aéあ" then 2 else 3 end }
op("s.freeze.frozen?", S) { |s| s.freeze.frozen? }
op("s.each_line(chomp: true).to_a", S) { |s| s.each_line(chomp: true).to_a }
op("s.each_byte.to_a", S) { |s| s.each_byte.to_a }
op("String.new(s)", S) { |s| String.new(s) }
op("String.new(s, encoding: \"BINARY\")", S) { |s| String.new(s, encoding: "BINARY") }
op("s.tr(\"あ\", \"x\")", S) { |s| s.tr("あ", "x") }
op("s.dup.reverse!", S) { |s| s.dup.reverse! }
op("s.dup.squeeze!", S) { |s| s.dup.squeeze! }
op("s.dup.tr!(\"a\", \"b\")", S) { |s| s.dup.tr!("a", "b") }
op("s.dup.delete!(\"b\")", S) { |s| s.dup.delete!("b") }
op("s.bytes.pack(\"C*\") == s.b", S) { |s| s.bytes.pack("C*") == s.b }
op("s.byterindex(\"b\")", S) { |s| s.byterindex("b") }
op("s.byteindex(/b/)", S) { |s| s.byteindex(/b/) }
op("s =~ /\\W/", S) { |s| s =~ /\W/ }
op("s =~ /b\\b/", S) { |s| s =~ /b\b/ }
op("s =~ /[[:alpha:]]/", S) { |s| s =~ /[[:alpha:]]/ }
op("s =~ /[^a]/", S) { |s| s =~ /[^a]/ }
op("s.scan(/[a-z]+/)", S) { |s| s.scan(/[a-z]+/) }
op("s.gsub(\"\", \"-\")", S) { |s| s.gsub("", "-") }
op("s.gsub(//, \"-\")", S) { |s| s.gsub(//, "-") }
op("s =~ /\\xE3/n", S) { |s| s =~ /\xE3/n }
op("s =~ /\\u3042/", S) { |s| s =~ /\u3042/ }
op("s.unpack(\"a1 a*\")", S) { |s| s.unpack("a1 a*") }
op("s.each_char.with_index.to_a", S) { |s| s.each_char.with_index.to_a }
op("s.dump.undump == s", S) { |s| s.dump.undump == s }
