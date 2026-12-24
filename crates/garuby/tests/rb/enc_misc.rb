# encoding: utf-8
# String and its encoding (enc-1, 2026-12-24): interpolation, inspect, Regexp, messages.
b = "a".b; x = "\xff".b; u="é"
p "#{b}".encoding, "#{b}a".encoding, "#{x}".encoding, "#{x}a".encoding, "#{1}a".encoding, "#{b}#{b}".encoding, "#{x}#{b}".encoding, :"#{b}".encoding, :"#{x}".encoding, /#{b}/.encoding, /#{x}/.encoding, "#{""}".encoding, "#{"".b}".encoding,"#{b} ".encoding, <<A.encoding, %W[#{b}][0].encoding, %W[#{b}a][0].encoding
#{b}
A
p (begin; "#{x}é"; rescue => e; e.message; end), (begin; "é#{x}"; rescue => e; e.message; end), (begin; "#{u}#{x}"; rescue => e; e.message; end), (begin; "#{x}#{u}"; rescue => e; e.message; end)
w = "a".encode("UTF-16LE")
p((begin; "#{w}"; rescue => e; e.message; end), (begin; "#{w}a"; rescue => e; e.message; end), (begin; "a#{w}"; rescue => e; e.message; end))
p "\x7f", "\x01", "\0", "​", " ", "\u{10ffff}", "\u{e000}", "\x01".b, "\x7f".b, "\e", "#a", "\#{", "#", "\u0085"
def r(x)= p([x.source, x.source.encoding, x.encoding, x.options, x.fixed_encoding?, x.inspect, x.inspect.encoding, x.to_s, x.to_s.encoding]) 
r(/a/); r(/é/); r(/a/n); r(/a/u); r(/\xff/n); r(/あ/); r(/\xe3\x81\x82/); r(Regexp.new("a".b)); r(Regexp.new("\xff".b)); r(Regexp.new("a",16)); r(Regexp.new("a",32)); r(/a/e); r(/a/s); r(Regexp.new("é".encode("ISO-8859-1")))
["\xff"].each{|s| begin; Regexp.new(s); rescue => e; p e.class,e.message; end}
begin; Regexp.new("é",32); rescue => e; p e.class,e.message; end
def mm(a,b); p(a =~ b); rescue => e; p e.class, e.message; end
mm(/é/, "é".b); mm(/é/, "e".b); mm(/a/, "\xffa"); mm(/a/,"\xffa".b); mm(/\xff/n,"é"); mm(/\xff/n,"a\xff".b); mm(/a/n,"éa"); mm(/a/u,"\xffa".b); mm(/./,"\xe3\x81".b); mm(/a/, "a".encode("UTF-16LE"))
p $~&.string&.encoding
"é" =~ /./; p $~[0].encoding, $`.encoding
def t; p yield; rescue => e; p e.class, e.message; end
d="\x81-".b; c="あい"
t { "#{d}é#{c}" }
t { "#{"é".ljust(6, "é")}é#{"#{d}é#{c}"}" }
t { c.include?("#{"é".ljust(6, "é")}é#{"#{d}é#{c}"}") }
a="0".dup.force_encoding("US-ASCII")
t { "#{d.chars.last}-#{d.to_sym.to_s}" }
e = "é".dup.force_encoding("US-ASCII")
t { "#{e}-#{"aé"}-#{e}" }
t { "#{e}-#{c}-#{e}" }
t { "x"=~/a/ ; "%s|%s" % [e, c] }
t { [200].pack("C").sub("a", "\u{1f600}".b).byteslice(1..).to_s == ("%s|%s" % [e, c]) }
t { "\u{1f600}".swapcase + "\x82".dup.force_encoding("US-ASCII").tr("^a","") }
t { "é".index(e) }
t { "é".index("\xff") }
t { "aé".index("a\xffb".b.chars.last) }
t { "aé".index(["é".b].join.chars.last) }
# \w, \d and \s are ASCII; [[:word:]] and \b are not
p "é" =~ /\w/, "é" =~ /\W/, "é" =~ /[[:word:]]/, "é" =~ /[[:alpha:]]/, "aé" =~ /a\b/, "é".b =~ /[[:alpha:]]/, "１" =~ /[[:digit:]]/, "１" =~ /\d/, "\u3000" =~ /\s/
# a range of Strings is made as far as it is read
p ("a".."zzzzzzzzzz").first(3), ("a".."zzzzzzzzzz").each { |x| break x if x == "ac" }, (""..).class, ("".."b").to_a, (:a..:e).to_a, ("é".."ë").to_a, ("あ".."お").to_a
# Symbols
p :é.encoding, :a.encoding, "\xff".b.to_sym, "\xff".b.to_sym.encoding, "\xff".b.to_sym.equal?("\xff".b.to_sym), "é".to_sym == "é".b.to_sym, "a".to_sym.equal?("a".b.to_sym), "\xff".b.to_sym.size, { "\xff".b.to_sym => 1 }, [:é, "\xff".b.to_sym].inspect
begin; "\xff".to_sym; rescue EncodingError => e; p e.class, e.message; end
# byte methods and packs
p [1, 233].pack("CU").encoding, [233].pack("U").encoding, [1].pack("C").encoding, ["é"].pack("m").encoding, [233, 1].pack("UC").encoding, "\xe9".b.unpack1("H*").encoding, "é".unpack1("a*").encoding
s = +"aé"; s.append_as_bytes(0x1ff, "\xe3"); p s, s.encoding
s = +"héllo"; p s.byteindex("l"), s.byterindex("l"), (s.byteindex("l", 2) rescue $!.class), s.bytesplice(1, 2, "e"), s
p "é".dump, "é".dump.undump, "\xff\n\e#{1}".b.dump, 'a"#{'.dump, "é".encode("UTF-16LE").dump
p Random.bytes(200).size, Random.bytes(3).encoding
require "securerandom"; p SecureRandom.hex(16).size, SecureRandom.bytes(64).size
p __ENCODING__, Encoding.default_external.class, Encoding.find("binary"), Encoding.find("locale").class, (Encoding.find("nope") rescue $!), Encoding.list.size, Encoding.name_list.size, Encoding.aliases["BINARY"], Encoding::UTF_8.names.first(2), Encoding.compatible?("a", "b".b), Encoding.compatible?("é", "é".b), Encoding.compatible?(:a, "é"), Encoding.compatible?(/a/, "é"), Encoding.compatible?(Encoding::UTF_8, Encoding::BINARY), Encoding.compatible?(Encoding::UTF_8, "a".b)
