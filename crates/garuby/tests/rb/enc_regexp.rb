# encoding: utf-8
# Regexp.union, and a Regexp literal with interpolations: each piece in its own encoding (enc-1, 2026-12-24).
a = "é"; b = "\xff".b
p Regexp.union, Regexp.union("a"), Regexp.union("a.b", /c/i, "d"), Regexp.union(:d), Regexp.union(["x", "y"]), Regexp.union(/a/), Regexp.union([/a/, "b"]), Regexp.union(a, "z").encoding, Regexp.union("a", "b".b).encoding, Regexp.union(b).encoding
p((Regexp.union(a, b) rescue $!), (Regexp.union(1) rescue $!), (Regexp.union(nil, "a") rescue $!), (Regexp.new(["a"], 0) rescue $!.class))
x = "あ"; p(/#{x}é/, /a#{x}/.encoding, /#{"a"}/.encoding, /#{1}あ/.source, /#{x}/i.match?("aあ"), /#{x} # c
 b/x, (/#{x}#{b}/ rescue $!), (/#{x}/n rescue $!), /#{//}/, /a#{}b/, /#{/a/i}#{/b/m}/)
p "abc".byteslice(1, 2**63 - 1), ("abc".byteslice(2**64) rescue $!), "abc".byteslice(1..2**62), (("abc".dup[1..2**64] = "z") rescue $!)
p(/あ/, /あ\//, Regexp.new("あ/"), Regexp.new("あ\n"), Regexp.new("あ\t é"), Regexp.new("\xff\n".b), Regexp.new("a\nb"))
