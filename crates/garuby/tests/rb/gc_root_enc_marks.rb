# What a String's header says of its bytes, where CRuby itself is wrong after `lines` of a separator
# that cuts a character: the checking build's collector compares the two (heap/object.rs)
keep = []
s = "あいう\néa"
s.valid_encoding?
["\xE3", "\x81", "\x82", "\n", "あ", ""].each do |sep|
  keep << s.lines(sep) << s.lines(sep, chomp: true)
  s.each_line(sep) { |l| keep << l }
end
u = "ab\n\nc".encode("UTF-16LE")
u.valid_encoding?
keep << u.lines("") << [u, u].join("".encode("UTF-16LE")) << "%s%d" % [u, 1] << u.chomp("")
b = +"é"
b.valid_encoding?
b << 0x3042 << 97
b[0] = "x"
b.setbyte(-1, 0xff)
keep << b << b.byteslice(1, 2) << b.byteslice(1..)
GC.start
GC.start
p keep.flatten.map(&:b)
