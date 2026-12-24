# A shape test of an object is relied on until something may change the shape (docs/jit-opt.md 12):
# each thing that may, between two uses, in each form of code.  CRuby is the oracle.
class Meddler # an operand whose operators change the object
  def initialize(o, how) = (@o, @how = o, how)
  def go = @o.meddle(@how)
  def [](i) = (go; 1)
  def []=(i, v)
    go
  end
  def <<(x) = (go; self)
  def size = (go; 2)
  def +(x) = (go; 3)
  def <(x) = (go; true)
  def ===(x) = (go; true)
  def attr = (go; 4)
end
class Plain
  attr_accessor :attr
  def initialize = @attr = 4
end

# (`none` in the calls before: what never ran is no call in the machine code)
HOW = {
  none: proc { 1 },
  add: proc { @z = 1 },
  add_many: proc { @z1 = 1; @z2 = 2; @z3 = 3; @z4 = 4; @z5 = 5; @z6 = 6; @z7 = 7; @z8 = 8; @z9 = 9 },
  set: proc { instance_variable_set(:@n, 1) },
  remove: proc { remove_instance_variable(:@a) },
  remove_add: proc { remove_instance_variable(:@a); @y = 5; @a = 6 },
  freeze: proc { freeze },
  single: proc { def self.a = 77 },
  assign: proc { @a = 70; @b = 80 },
  dup: proc { d = dup; d.instance_variable_set(:@n, 1); d.remove_instance_variable(:@b) },
}

class O
  attr_accessor :a, :b, :c
  attr_reader :arr, :pl
  attr_writer :arr, :pl
  def initialize
    @a = 1; @b = 2; @c = 3
    @arr = [1, 2, 3]
    @pl = Plain.new
    @f = 1.5
  end
  def meddle(how) = send(DO[how])
  def get_a = @a
  def get_b = @b
  def set_a(x)
    @a = x
  end
  def set_b(x)
    @b = x
  end
  def rare(how, t)
    @c += 1
    meddle(how) if t || @c.odd? # (left to the interpreter in a clone)
    @c
  end
  def twice
    yield 1
    yield 2
  end
  def state = instance_variables.map { |n| v = instance_variable_get(n); "#{n}=#{v.is_a?(Array) || v.is_a?(Meddler) || v.is_a?(Plain) ? v.class : v}" }.join(" ")
end
# (methods: `instance_eval` would give each object a class of its own)
DO = HOW.to_h { |k, pr| [k, O.define_method(:"do_#{k}", &pr)] }
def meddle_with(o, how) = o.meddle(how)

# What stands between the two uses; `t`: this time it changes something.
BETWEEN = {
  call: "meddle(how)",
  other: "meddle_with(self, how)",
  inlined: "rare(how, t)",
  yield: "yield(self)",
  block: "[1].each { |q| meddle(how) }",
  aref: "@arr[0]",
  aset: "@arr[0] = 5",
  ltlt: "@arr << 5",
  size: "@arr.size",
  plus: "@f + 1.0",
  less: "@f < 1.0",
  attr: "@pl.attr",
  attr_set: "@pl.attr = 4",
  fiber: "Fiber.yield(self)",
}
FORMS = {
  read: "x = @a; y = @b; %s; r << x << y << @a << @b << @c << @a",
  write: "@a = i; @c = i; %s; @b = 8; @a = 7; r << @a << @c",
  cond: "x = @a; if i.even? then @b = 1 else %s end; r << @a << @b << x",
  loop: "k = 0; while k < 4; r << @a; if k == 2 then %s end; @b = k; r << @b; k += 1; end; r << @a",
  times: "3.times { |k| r << @a; if k == 1 then %s end; @b = k; r << @b << @a }; r << @c",
  given: "twice { |k| r << @a; %s; @b = k; r << @b }; r << @a << @b",
  callee: "r << get_a << get_b; %s; set_b(5); r << get_a << get_b; set_a(6); r << get_a << @a",
}
BETWEEN.each do |bn, b|
  FORMS.each do |fn, f|
    O.class_eval "def #{fn}_#{bn}(i, t, how)\n  r = []\n  #{f % b}\n  r\nend"
  end
end

# The operand of the ops that call a method of theirs for what is no Array or Float.
def bait(o, bn, how)
  case bn
  when :aref, :aset, :ltlt, :size then o.arr = Meddler.new(o, how)
  when :plus, :less then o.instance_variable_set(:@f, Meddler.new(o, how))
  when :attr, :attr_set
    o.pl = m = Meddler.new(o, how)
    def m.attr=(x)
      go
    end
  end
end

def one(o, name, bn, i, t, how)
  o.arr = [1] if bn == :ltlt
  bait(o, bn, how) if t || i > 30 # (by then the slow path has run too)
  r = if bn == :fiber
    f = Fiber.new { o.send(name, i, t, how) }
    r = f.resume
    while r.equal?(o)
      o.meddle(how) if (o.instance_variable_get(:@n) || 0) == 0
      r = f.resume
    end
    r
  else
    o.send(name, i, t, how) { |x| x.meddle(how) }
  end
  r.inspect
rescue FrozenError, NameError => e
  e.class.to_s
end

BETWEEN.each_key do |bn|
  FORMS.each_key do |fn|
    name = :"#{fn}_#{bn}"
    seen = Hash.new(0)
    o = O.new
    40.times { |i| seen[one(o, name, bn, i, false, :none)] += 1 }
    puts "#{name} #{seen.size} #{seen.keys.last}"
    HOW.each_key do |how|
      two = [40, 41].map do |i|
        o = O.new
        r = one(o, name, bn, i, true, how)
        "#{r} | #{o.state}"
      end
      puts "  #{how}: #{two.uniq.join("; ")}"
      3.times { |i| one(O.new, name, bn, i, false, :none) }
    end
  end
end

# Two names of one object, two objects of one class, an object that is not `self`.
def names(o, p, q, how)
  r = [o.a, p.a, q.a]
  o.b = 5
  meddle_with(q, how)
  p.b = 6
  r << o.a << p.a << q.a << o.b << q.b
end
[:same, :two].each do |k|
  60.times do |i|
    o = O.new
    p = k == :same ? o : O.new
    q = i.odd? ? p : O.new
    how = i < 40 ? :none : HOW.keys[(i - 40) % HOW.size]
    r = begin names(o, p, q, how).inspect rescue $!.class end
    puts "#{k} #{how} #{r} #{o.state} | #{q.state}" if i >= 40
  end
end

# Objects of several shapes at one site, and a shape that grows while the code stays.
class Poly
  def initialize(k)
    @x = 1 if k & 1 == 1
    @a = k
    @y = 2 if k & 2 == 2
    @b = k + 1
  end
  def sum = (@s = @a + @b; @a + @b + @s)
  def grow(n)
    instance_variable_set(:"@g#{n}", n)
    @a += 1
    @b += @a
    @a + @b
  end
end
t = 0
4000.times { |i| t += Poly.new(i & 3).sum }
p t
o = Poly.new(3)
p (1..60).map { |n| 10.times { o.grow(n) }; o.grow(n) }.last(3)
p o.instance_variables.size
# a loop in which the object changes for good
class Late
  def run(n)
    @a = 0
    @s = 0
    i = 0
    while i < n
      @a += 1
      @s += @a
      @late = i if i == 500
      freeze if i == 900
      i += 1
    end
    @s
  rescue FrozenError
    [i, @a, @s, @late]
  end
end
p Late.new.run(400), Late.new.run(800), Late.new.run(1000)
