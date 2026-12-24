# The first use of an encoding loads encoding.rb, which collects: the argument that names the
# encoding is read after that (enc-1, 2026-12-24).
#   actual (before the merge, GARUBY_GC_POISON=1): a panic, the name was a stale reference
s = String.new("ab" + "c", encoding: "US-" + "ASCII")
p s, s.encoding
p (String.new("a" * 3, encoding: "bogus" + "-enc") rescue [$!.class, $!.message])
p 233.chr("ISO-" + "8859-1").bytes
