def t(x)
  case x
  when String then p x.bytes
  when Array then p x.map { |e| e.is_a?(String) ? e.bytes : e }
  else p x
  end
end

def e
  yield
rescue Exception => ex
  puts "#{ex.class}: #{ex.message}"
end

t [1, 2, 3].pack("C*")
t [65, 66].pack("CC")
t [-1, 255, 256].pack("C*")
t [-2].pack("c")
t [1, 2].pack("S2")
t [1].pack("n")
t [1].pack("v")
t [1].pack("N")
t [1].pack("V")
t [-1].pack("l")
t [-1].pack("l<")
t [1].pack("l>")
t [1].pack("L!")
t [1].pack("s!")
t [1].pack("i")
t [1].pack("I>")
t [1, 2].pack("q*")
t [-3].pack("q>")
t [1].pack("Q")
t [1].pack("j")
t [1.9].pack("C")
t ["abc"].pack("a")
t ["abc"].pack("a5")
t ["abc"].pack("a*")
t ["abc"].pack("A5")
t ["abc"].pack("Z5")
t ["abc"].pack("Z*")
t ["abc"].pack("Z2")
t [nil].pack("a2")
t ["abc", "de"].pack("a2a*")
t ["0110"].pack("B*")
t ["0110"].pack("b*")
t ["1"].pack("B")
t ["10101010111"].pack("B*")
t ["1"].pack("B20")
t ["616263"].pack("H*")
t ["616"].pack("H*")
t ["616263"].pack("h*")
t ["abc"].pack("H*")
t ["41"].pack("H10")
t ["abc"].pack("m")
t ["abc" * 40].pack("m")
t ["abc" * 40].pack("m0")
t ["abcd"].pack("m0")
t ["abc" * 40].pack("m30")
t [""].pack("m")
t ["abc"].pack("u")
t ["abcd" * 20].pack("u")
t ["abc=\x01\xc3\xa9 \n x\t\n"].pack("M")
t [12].pack("M")
t ["a" * 100].pack("M")
t [0, 1, 127, 128, 300, 16384].pack("w*")
t [0x20ac, 65, 0x1f600].pack("U*")
t [0x7ff, 0x800, 0xffff, 0x10000].pack("U*")
t [1, 2].pack("Cx2C")
t [1, 2].pack("CCX")
t [1, 2].pack("C@4C")
t [1, 2, 3].pack("C3@1")
t [1.5].pack("E")
t [1.5].pack("G")
t [1.5].pack("e")
t [1.5].pack("g")
t [1.5, -2.25].pack("d*")
t [1.5].pack("f")
t [3].pack("d")
t [1, 2].pack("C # comment\n C")
t [1, 2].pack("C C")
e { [1].pack("CC") }
e { ["a"].pack("C") }
e { [nil].pack("C") }
e { [1].pack("y") }
e { [1].pack("C!") }
e { [1].pack("s<>") }
e { [1].pack(1) }
e { [-1].pack("w") }
e { [1].pack("X") }
e { [1.0].pack("a") }
e { ["a"].pack("f") }
b = "xy"
[65, 66].pack("C*", buffer: b)
t b
t [].pack("")
t [].pack("C*")

s = "\x01\x02\x03\x04\x05\x06\x07\x08\xff\xfe"
t s.unpack("C*")
t s.unpack("c*")
t s.unpack("C3")
t "ab".unpack("C4")
t s.unpack("S*")
t s.unpack("s*")
t s.unpack("n*")
t s.unpack("v*")
t s.unpack("N2")
t s.unpack("V2")
t s.unpack("l<")
t s.unpack("l>")
t s.unpack("L!")
t s.unpack("q")
t s.unpack("q>")
t s.unpack("i2")
t s.unpack("I>")
t s.unpack("CxC")
t s.unpack("C@3C")
t s.unpack("C3X2C")
t s.unpack("C*", offset: 8)
t s.unpack("C", offset: 2)
t s.unpack1("C", offset: 3)
e { s.unpack("C", offset: 11) }
e { s.unpack("C", offset: -1) }
e { s.unpack("x20") }
e { s.unpack("X") }
e { s.unpack("@20") }
e { s.unpack("y") }
t "abc  \0 ".unpack("A*")
t "abc  \0 ".unpack("a*")
t "abc\0def".unpack("Z*")
t "abc\0def".unpack("Z*Z*")
t "abc\0def".unpack("Z5a")
t "abcdef".unpack("a2a2")
t "abcdef".unpack("a")
t "abcdef".unpack("a10")
t "abc".unpack("H*")
t "abc".unpack("h*")
t "abc".unpack("H3")
t "abc".unpack("H")
t "abc".unpack("B*")
t "abc".unpack("b*")
t "abc".unpack("B10")
t "abc".unpack("b")
t "abc".unpack1("H*")
t "€éA".unpack("U*")
t "€éA".unpack("U2")
t "€".unpack("C*")
e { "\xff".unpack("U") }
t "YWJj\n".unpack("m")
t "YWJj".unpack1("m")
t "YWJjZA==\n".unpack("m")
t "YWJjZA".unpack("m")
t "YW Jj!".unpack("m")
t "YWJjZA==".unpack("m0")
e { "YWJjZA".unpack("m0") }
e { "YWJjZA=".unpack("m0") }
e { "YWJj\n".unpack("m0") }
t "".unpack("m")
t "#86)C\n".unpack("u")
t ["abcd" * 20].pack("u").unpack("u")
t "abc=3D=\nd=E2=82=AC".unpack("M")
t "a=zz".unpack("M")
t [0, 1, 127, 128, 300, 16384].pack("w*").unpack("w*")
t [1, 2, 3].pack("w3").unpack("w2")
t [1.5, -2.25, 0.0].pack("E*").unpack("E*")
t [1.5, -2.25].pack("G*").unpack("G*")
t [1.5, -2.25].pack("e*").unpack("e*")
t [1.5, -2.25].pack("g*").unpack("g*")
t [1.5].pack("d").unpack("d")
t [1.5].pack("f").unpack("f")
t [1.0 / 3].pack("d").unpack1("d")
t [Float::INFINITY, -Float::INFINITY].pack("E*").unpack("E*")
t [Float::NAN].pack("E").unpack1("E").nan?
t "abc".unpack("e")
t "abc".unpack("e2")
t "".unpack("C")
t "".unpack("C*")
t "".unpack("a")
t "".unpack("U")
t "abc".unpack(" a  b ")
r = []
x = "abc".unpack("C*") { |v| r << v }
t r
t x
t "abc".unpack1("@1a")
t "\xff\xff".unpack1("s")
t "\xff\xff".unpack1("S")
t "\xff\xff\xff\xff".unpack1("l")
t "\x00\x00\x00\x80".unpack1("l")
t "\x00\x00\x00\x80".unpack1("L")
