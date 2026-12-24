# The String builtins that write the bytes straight into the new block (`+`, `<<`, `dup`, `*`,
# interpolation, `[]`, Integer#to_s) and the ops' own String cases (opt_plus, opt_eq, opt_ltlt).
def add(a, b) = a + b
def app(a, b) = a << b
def eq(a, b) = [a == b, a != b, a.eql?(b), a === b]
def dup_of(s) = s.dup
def interp(a, b) = "<#{a}|#{b}>"
def sz(s) = [s.size, s.length, s.bytesize, s.empty?]
class Sub < String
  attr_accessor :tag
end

def err
  yield
rescue => e
  "#{e.class}: #{e.message}"
end

# lengths around the words and the short copies, across the size of a large block
lens = [0, 1, 2, 3, 4, 7, 8, 9, 15, 16, 17, 31, 33, 100, 4087, 4095, 4096, 5000]
40.times do |turn|
  sum = 0
  lens.each_with_index do |n, i|
    a = ("abcdefghijklmnopqrstuvwxyz" * (n / 26 + 1))[0, n]
    m = lens[(i + turn) % lens.size]
    b = ("0123456789" * (m / 10 + 1))[0, m]
    c = add(a, b)
    raise "+ #{n} #{m}" unless c.size == n + m && c[0, n] == a && c[n, m] == b
    d = dup_of(a)
    raise "dup #{n}" unless d == a && !d.equal?(a)
    e = app(d, b)
    raise "<< #{n} #{m}" unless e.equal?(d) && d == c && a.size == n
    f = interp(a, b)
    raise "interp #{n} #{m}" unless f == "<" + a + "|" + b + ">"
    app(d, d)
    raise "<< self #{n} #{m}" unless d == c + c && d.size == 2 * (n + m)
    raise "* #{n}" unless a * 3 == a + a + a && a * 0 == "" && a * 1 == a
    raise "==" unless eq(c, a + b) == [true, true, true, true].tap { |x| x[1] = false }
    sum += c.sum + d.size
  end
  p sum if turn % 13 == 0
end

# self appended again and again; a String built in small steps
s = +"ab"
12.times { s << s }
p s.size, s == "ab" * 4096
t = +""
3000.times { |i| t << "k" << i.to_s << "," }
p t.size, t[-12..], t.sum

# many bytes a character, not UTF-8
u = "日本語テキスト"
p add(u, "x"), add("x", u), interp(u, "é"), app(u.dup, u), sz(u), u[1, 2], u[-2..], u[2], u[7], u[7, 1], u[8, 1], u * 2, eq(u, "日本語テキスト"), eq(u, "日本")
["\xE3\x81", "a\xffb", "\xE3\x81\x82\xE3", "\xF0\x9F\x98a", "é\xC3x"].each do |x|
  p x.size, (0...x.size).map { |i| x[i].bytes }, x[1..].bytes, x[1, 0].bytes, x[-2..].bytes
  p [add(x, "z"), add("z", x), app(x.dup, x), interp(x, x), x * 2, "ab".dup.concat(x, "x"), dup_of(x)].map(&:bytes)
  p x.include?("\x81"), x["\x81"], x["a"], x.include?("")
end

# Integer#to_s
[0, 1, 9, 10, 99, 100, -1, -10, 1234567890123, 2**62 - 1, -2**62, 2**62, -2**62 - 1, 2**64].each { |n| p n.to_s, "#{n}", n.to_s(16), n.to_s.size }
p 255.to_s(2), err { 1.to_s(1) }, err { 1.to_s(37) }, "#{1.5}#{nil}#{true}#{false}#{:sym}"

# frozen
fz = "froz".freeze
20.times do
  err { app(fz, "x") }
end
p err { app(fz, "x") }, err { fz << 65 }, fz, dup_of(fz).frozen?, add(fz, "").frozen?, fz.clone.frozen?, fz.to_s.equal?(fz), interp(fz, fz).frozen?

# subclasses
q = Sub.new("sub")
q.tag = [1]
r = dup_of(q)
p r.class, r.tag, r.tag.equal?(q.tag), add(q, "x").class, (q * 2).class, interp(q, q).class, q[0, 1].class, app(q, q).class, q, r, add("x", q), eq("subsub", q), eq(q, "subsub")

# instance variables, object ids, singleton methods
v = +"iv"
v.instance_variable_set(:@a, 1)
id = v.object_id
w = dup_of(v)
p w.instance_variable_get(:@a), w.object_id == id, v.object_id == id, app(v, "x").object_id == id
def v.shout = upcase
p v.shout, err { dup_of(v).shout }, app(v, "y"), add(v, "z"), v.clone.shout

# arguments that are no Strings
class ToStr
  def to_str = "conv"
end
class ToStrFreezes
  def initialize(s) = @s = s
  def to_str = (@s << "during"; "conv")
end
p add("a", ToStr.new), app(+"a", ToStr.new), app(+"a", 0x3042), "a" == 1, "a" != nil, eq("a", :a), err { add("a", 1) }, err { add("a", nil) }, err { app(+"a", nil) }, err { app(+"a", -1) }, err { "a" * -1 }
x = +"a"
p add(x, ToStrFreezes.new(x)), x
x = +"a"
p app(x, ToStrFreezes.new(x)), x

# the receiver changed by a to_int
class Chop
  def initialize(s) = @s = s
  def to_int = (@s.clear; 1)
end
x = +"abcdef"
p x[Chop.new(x), 3], x
x = +"abcdef"
p x[0, Chop.new(x)], x
p err { "abc"["b", 1, 2] }, "abc"[1.9], "abc"[-4], "abc"[3], "abc"[3, 1], "abc"[4, 1], "abc"[3..], "abc"[4..], "abc"[1..-1], "abc"[1...-1], "abc"[..1], "abc"["bc"], "abc"["cb"], "abc"[1, -1], "abc".byteslice(1, 9), "abc".byteslice(3), "abc".byteslice(3, 1)

# a to_int that makes the receiver longer or shorter: the ends of a Range are of the length before
class Grow
  def initialize(s, i) = (@s = s; @i = i)
  def to_int = (@s << "defg"; @i)
  def <=>(o) = 0
end
class Shrink < Grow
  def to_int = (@s.replace("a"); @i)
end
[[Grow, 1], [Grow, -1], [Shrink, 1], [Shrink, 2], [Shrink, -1]].each do |c, i|
  x = +"abc"
  p x[c.new(x, i)..], x
  x = +"abc"
  p x[..c.new(x, i)], x
  x = +"abc"
  p x[c.new(x, i)], x
  x = +"abc"
  p x[c.new(x, i), 9], x
end
p "abcdef".byteslice(-7..), "abcdef".byteslice(-6..), "abcdef".byteslice(-2..), "abcdef".byteslice(..-7), "abcdef".byteslice(6..), "abcdef".byteslice(7..)

# a to_str that freezes the receiver
class ToStrFrz
  def initialize(s) = @s = s
  def to_str = (@s.freeze; "x")
end
x = +"a"
p err { app(x, ToStrFrz.new(x)) }, x
x = +"a"
p err { x.concat("b", ToStrFrz.new(x)) }, x
p err { fz << nil }, err { fz.concat }

# == of what has to_str is its own ==
class Eqs
  def initialize(v) = @v = v
  def ==(o) = @v
  def to_str = "abc"
end
class EqR
  def ==(o) = 3
  def respond_to?(m, priv = false) = m == :to_str
end
class EqPriv
  def ==(o) = true
  private def to_str = "abc"
end
p eq("abc", Eqs.new(true)), eq("abc", Eqs.new(nil)), eq("abc", EqR.new), eq("abc", EqPriv.new), eq("abc", BasicObject.new)

p String.instance_method(:dup).owner, "ab".dup.send(:initialize_copy, "xyz"), err { fz.send(:initialize_copy, "a") }, err { (+"a").send(:initialize_copy, 1) }
