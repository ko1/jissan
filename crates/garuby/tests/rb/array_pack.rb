# Array#pack in Rust (pack.rs): each directive, count and modifier, the conversions, buffer:.
class I; def initialize(n) = @n = n; def to_int = @n; end
class T; def initialize(s) = @s = s; def to_str = @s; end
class BadI; def to_int = "x"; end
class BadS; def to_str = 1; end
class MM; def method_missing(n, *a) = n == :to_int ? 65 : n == :to_str ? "mm" : super; def respond_to_missing?(n, p = false) = %i[to_int to_str].include?(n); end
class F < Numeric; def to_f = 2.5; end
class G; def to_f = 2.5; end
class Bo < BasicObject; end
def t(a, f, **k)
  r = begin
    a.pack(f, **k).bytes.map { |c| c.to_s(16).rjust(2, "0") }.join
  rescue Exception => e
    "#{e.class}: #{e.message.match?(/[^ -~]/) ? e.message.size : e.message}"
  end
  $n = ($n || 0) + 1
  puts "#{$n} #{f.is_a?(String) && f.match?(/[^ -~]/) ? f.bytes.inspect : f.is_a?(String) ? f : f.class} #{r}"
end
ints = [0, 1, -1, 127, 128, 255, 256, 65535, 65536, -32768, 2**31, -2**31, 2**32, 2**61, 2**62, 2**62-1, -2**62, -2**62-1, 2**63, -2**63, 2**64, 2**64-1, -2**64, 2**100+12345, -(2**100)-7, 64, -64, 63, -65, 8191, 8192, -8192, 1.9, -1.9, 1e20]
objs = [nil, true, false, "str", :sym, [1], {}, I.new(300), I.new(2**70), BadI.new, MM.new, Rational(7, 2), Float::NAN, Float::INFINITY, Object.new]
%w[c C s S i I l L q Q j J n N v V].each do |d|
  ["", "_", "!", "<", ">", "!<", ">_", "<>", "<<", "__"].each do |m|
    t(ints, "#{d}#{m}*")
    t([1, 2, 3], "#{d}#{m}2")
    t([1], "#{d}#{m}2")
  end
  objs.each { |o| t([o], d) }
  t([1, I.new(5), 2, MM.new, 3], d + "*")
  t([], d); t([], d + "*"); t([], d + "0"); t([1, 2, 3], d + "0" + d)
end
%w[U w r R].each do |d|
  ints.each { |i| t([i], d) }
  objs.each { |o| t([o], d) }
  t([1, 300, 70000], d + "*"); t([1], d + "2"); t([], d + "*")
  t([0x7ff, 0x800, 0xffff, 0x10000, 0x1fffff, 0x200000, 0x3ffffff, 0x4000000, 0x7fffffff], d + "*")
  t([0x80000000], d)
end
flts = [0.0, -0.0, 1.0, -1.5, 1e300, -1e300, 1e-300, 3.4028234663852886e38, 3.4028235e38, 3.40282356e38, 3.5e38, -3.5e38, 1.4e-45, 1e-46, Float::NAN, -Float::NAN, Float::INFINITY, -Float::INFINITY, 1, 2**70, -3, Rational(1, 3)]
%w[d D f F e E g G].each do |d|
  flts.each { |x| t([x], d) }
  t(flts[0, 4], d + "*"); t(flts[0, 4], d + "3"); t([1.0], d + "2"); t([1.0], d + "<")
  [nil, true, false, "1.5", :a, F.new, G.new, Object.new, [1]].each { |o| t([o], d) }
end
strs = ["", "a", "ab", "abc", "abcd", "10110", "1011001110", "zZ9@`", "\x00\xff\x80", "héé", "x" * 70, "f", "0f1e2d3", "AZaz09!"]
%w[a A Z b B h H].each do |d|
  strs.each { |s| ["", "*", "0", "1", "3", "8", "17"].each { |c| t([s], d + c) } }
  [nil, true, 1, :a, T.new("tstr"), BadS.new, MM.new, Object.new, [1]].each { |o| t([o], d + "*"); t([o], d + "5") }
  t([], d); t(["a", "b"], d); t(["a", "b"], d + "2" + d + "*"); t(["ab"], d + "<"); t(["ab"], d + "!")
end
%w[m u M].each do |d|
  (strs + ["a" * 45, "a" * 46, "b" * 200, "c" * 400, "tab \t\nx \n\n=", "é" * 40]).each { |s| ["", "*", "0", "3", "10", "64", "100"].each { |c| t([s], d + c) } }
  [nil, true, 1, 1.5, :a, Object.new.then { |o| def o.to_s = "objs"; o }, [1, "a"]].each { |o| t([o], d) }
  t([], d); t([], d + "0")
end
["x", "x3", "x0", "x*", "X", "X2", "X0", "X*", "X9", "@", "@0", "@1", "@4", "@20", "@*", "x!4", "x!8", "x!0", "x!", "x!s", "x!l", "x!l!", "x!q", "x!d", "x!f", "x!s<", "x!z", "x!*", "@!4", "@!q", "@!", "X!4", "X!", "x!3", "@!5", "x!c", "x!p"].each do |s|
  t([1, 2, 3, 4, 5, 6], "C3#{s}C"); t([1, 2, 3], s); t([1, 2, 3, 4], "s2#{s}s")
end
["%", "y", "C y", "C#comment", "C#comment\nC", "C C", "C\tC\nC\vC\fC\rC", "  ", "", "C99999999999999999999", "C9223372036854775807", "C9223372036854775808", "C18446744073709551615", "Cz", "C\0", "C*C", "C1C1", "a1#", "n<", "U<", "w!", "C*<", "C 2", "3C", "*", "_", "!", "<", "y\n"].each { |f| t([65, 66, 67, 68, 69, 70], f) }
["U0C", "CU", "UC", "U0U", "C0U"].each { |f| t([0xe3, 0x81], f); t([0xe3], f) }
t([1], nil); t([1], 1); t([1], :C); t([1], T.new("C")); t([1], BadS.new)
# buffer:
b = +"abc"; t([1, 2], "C2", buffer: b); p b.bytes
b = +"abc"; t([1, 2], "@1C", buffer: b); p b.bytes
b = +"abc"; t([1, 2], "XC", buffer: b); p b.bytes
b = +"abc"; t([1, 2], "x!2C", buffer: b); p b.bytes
b = +"abc"; t([1, 2], "@!2C", buffer: b); p b.bytes
b = +"abc"; t([1, 2], "X9C", buffer: b); p b.bytes
b = +"abc"; t([1, nil], "C2", buffer: b); p b.bytes
b = +"abc"; t([1], "C2", buffer: b); p b.bytes
b = +"abc"; r = [1].pack("C", buffer: b); p r.equal?(b)
b = +"abc"; t([b], "a*", buffer: b); t([b], "m", buffer: b); t([b], "M", buffer: b)
t([1], "C", buffer: "x".freeze); t([1], "C", buffer: 1); t([1], "C", buffer: nil); t([1], "C", buffer: :a)
t([1], "C", foo: 1); t([1], "C", foo: 1, bar: 2)
def e = (yield; 0) rescue puts("#{$!.class}: #{$!.message}")
e { [1].pack }
e { [1].pack("C", "C") }
e { [1].pack("C", {buffer: +""}) }
# what a conversion changes
a = [1, nil, 3]
x = Object.new; x.define_singleton_method(:to_int) { a.clear; 7 }; a[1] = x
t(a, "C*")
a = [1, nil, 3]
x = Object.new; x.define_singleton_method(:to_int) { a << 9; 7 }; a[1] = x
t(a, "C*"); p a.map(&:class)
a = [nil, 3]
x = Object.new; x.define_singleton_method(:to_int) { raise "boom" }; a[0] = x
t(a, "C*")
class S2 < Array; end
t(S2.new([1, 2]), "C*")
t([1, 2].freeze, "C*")
begin
  [nil].pack("C")
rescue => e
  puts e.backtrace[0][/in .*/]
end
