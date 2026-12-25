# Class#new in machine code (docs/jit.md 5.15): the object in line, `initialize` a native call.
# Each case runs often enough to be compiled at the default threshold too.

def lines(e) = e.backtrace.map { |l| l.sub(/\A.*?:(\d+):in /, '\1 ') }

class Pt
  def initialize(x, y)
    @x = x
    @y = y
  end
  attr_reader :x, :y
  def sum = @x + @y
end

class Empty; end

def mk_pt(i) = Pt.new(i, i + 1)
def mk_empty = Empty.new

t = 0
300.times { |i| t += mk_pt(i).sum }
p t
p mk_empty.class, mk_empty.instance_variables, mk_empty.equal?(mk_empty)
a = (0...100).map { mk_empty }
p a.uniq.size, a.all? { |o| o.class == Empty }; a = nil # (a variable keeps its object: GC stress would copy it each time)

# the result is not used
def drop(i)
  Pt.new(i, i)
  Empty.new
  i
end
p (0...100).sum { |i| drop(i) }

# `initialize` raises: the caller sees no object, the next call is fine
class Picky
  @@made = []
  def self.made = @@made
  def initialize(x)
    @a = x
    raise ArgumentError, "no #{x}" if x % 7 == 3
    @b = x
    @@made << self
  end
  attr_reader :a, :b
end
def mk_picky(i) = Picky.new(i)
r = []
60.times do |i|
  o = nil
  begin
    o = mk_picky(i)
    r << o.b
  rescue ArgumentError => e
    r << e.message
    r << o
    r << lines(e).first(3) if i == 3
  end
end
p r; r = nil # (a variable keeps its object: GC stress would copy it each time)
p Picky.made.size, Picky.made.map(&:a).sum

# the wrong number of arguments
def bad_argc(n)
  n == 0 ? Pt.new : Pt.new(1, 2, 3)
rescue ArgumentError => e
  e.message
end
p (0...40).map { |i| bad_argc(i % 2) }.uniq
def bad_empty(i)
  i % 2 == 0 ? Empty.new : Empty.new(1)
rescue ArgumentError => e
  e.message
end
p (0...40).map { |i| bad_empty(i).class }.uniq, bad_empty(1)

# `initialize` is private, and stays so
p Pt.private_instance_methods(false).include?(:initialize)
p (begin; mk_pt(1).initialize(1, 2); rescue NoMethodError => e; e.class; end)

# a collection in `initialize`
class Heavy
  def initialize(n)
    @n = n
    @junk = Array.new(50) { |i| "s#{i}" * 3 }
    @sum = @junk.sum(&:size)
    GC.start if n % 16 == 0
    @m = n * 2
  end
  attr_reader :n, :m, :sum
end
def mk_heavy(i) = Heavy.new(i)
hs = (0...200).map { |i| mk_heavy(i) }
p hs.sum(&:n), hs.sum(&:m), hs.map(&:sum).uniq; hs = nil # (a variable keeps its object: GC stress would copy it each time)

# `initialize` with a block, keywords, a splat, optional arguments: the interpreter's send
class Blk
  def initialize(x, &b) = @v = b ? b.call(x) : x
  attr_reader :v
end
class Kw
  def initialize(a, k: 1) = @v = a + k
  attr_reader :v
end
class Sp
  def initialize(*a) = @v = a
  attr_reader :v
end
class Op
  def initialize(a, b = a * 2) = @v = [a, b]
  attr_reader :v
end
def mk_blk(i) = Blk.new(i) { |x| x * 3 }
def mk_blk0(i) = Blk.new(i)
def mk_kw(i) = Kw.new(i, k: 5)
def mk_kw0(i) = Kw.new(i)
def mk_sp(i) = Sp.new(i, i, *[i])
def mk_op(i) = Op.new(i)
def mk_op2(i) = Op.new(i, 0)
p (0...50).sum { |i| mk_blk(i).v + mk_blk0(i).v + mk_kw(i).v + mk_kw0(i).v }
p mk_sp(2).v, mk_op(3).v, mk_op2(3).v, (0...50).map { |i| mk_sp(i).v.size + mk_op(i).v[1] + mk_op2(i).v[1] }.sum

# a subclass whose `initialize` calls super, and one that inherits it
class Pt3 < Pt
  def initialize(x, y, z)
    super(x, y)
    @z = z
  end
  def sum = super + @z
end
class Pt2 < Pt; end
def mk_pt3(i) = Pt3.new(i, 1, 2)
def mk_pt2(i) = Pt2.new(i, 1)
p (0...100).sum { |i| mk_pt3(i).sum + mk_pt2(i).sum }
p mk_pt2(1).class, mk_pt3(1).class, mk_pt3(1).instance_variables

# the same site with several classes
def mk_any(k, i) = k.new(i, i)
p (0...90).sum { |i| mk_any([Pt, Pt2, Pt][i % 3], i).sum }
p mk_any(Array, 2)
p mk_any(Pt2, 4).class

# the instance variables grow after the code was made: the first objects and the later ones
class Grow
  def initialize(n)
    @a = n
    @b = n + 1
  end
  def more
    @c = @a * 2
    @d = @b * 2
    @e = 5
    self
  end
  def all = [@a, @b, @c, @d, @e]
end
def mk_grow(i) = Grow.new(i)
gs = (0...80).map { |i| mk_grow(i) }
gs.each_with_index { |g, i| g.more if i >= 40 }
gs += (80...200).map { |i| mk_grow(i).more }
p gs[0].all, gs[39].all, gs[40].all, gs[199].all, gs.sum { |g| g.all.compact.sum }
p gs[0].instance_variables, gs[199].instance_variables; gs = nil # (a variable keeps its object: GC stress would copy it each time)

# many variables in `initialize`
class Wide
  def initialize(n)
    @a = n; @b = n; @c = n; @d = n; @e = n; @f = n; @g = n
  end
  def sum = @a + @b + @c + @d + @e + @f + @g
end
def mk_wide(i) = Wide.new(i)
p (0...300).sum { |i| mk_wide(i).sum }

# `initialize` on some paths only, and a frozen object
class Cond
  def initialize(n)
    @odd = true if n.odd?
    @n = n
    freeze if n % 5 == 0
  end
  def poke = @late = 1
  def state = [@odd, @n, frozen?]
end
def mk_cond(i) = Cond.new(i)
cs = (0...100).map { |i| mk_cond(i) }
p cs[0].state, cs[1].state, cs[2].state, cs[5].state
p cs.count { |c| (c.poke; true) rescue false }; cs = nil # (a variable keeps its object: GC stress would copy it each time)

# Class.new, Struct, an Exception's subclass, a class with singleton methods, a singleton class
Anon = Class.new do
  def initialize(v) = @v = v
  attr_reader :v
end
St = Struct.new(:a, :b)
class Err < StandardError
  def initialize(n)
    super("err #{n}")
    @n = n
  end
  attr_reader :n
end
class WithS
  def self.create(n) = new(n)
  def self.tag = :s
  def initialize(n) = @n = n
  attr_reader :n
end
def mk_anon(i) = Anon.new(i)
def mk_st(i) = St.new(i, i)
def mk_err(i) = Err.new(i)
def mk_ws(i) = WithS.new(i)
def mk_class = Class.new
def mk_obj = Object.new
def mk_str(i) = String.new("s#{i}")
def mk_arr(i) = Array.new(i % 3, i)
def mk_hash = Hash.new(7)
p (0...100).sum { |i| mk_anon(i).v + mk_st(i).a + mk_err(i).n + mk_ws(i).n + WithS.create(i).n }
p mk_err(4).message, mk_st(1), mk_class.class, mk_obj.class, mk_str(3), mk_arr(5), mk_hash[1]
p (0...50).map { mk_class }.uniq.size, (0...50).map { |i| mk_str(i).size + mk_arr(i).size }.sum
def mk_sing(o) = o.singleton_class.new
p (begin; 40.times { mk_sing("x") }; rescue TypeError => e; e.message; end)
def mk_mod(m) = m.new
p (begin; 40.times { mk_mod(Comparable) }; rescue NoMethodError => e; e.class; end)
def mk_int = Integer.new
p (begin; 40.times { mk_int }; rescue NoMethodError => e; e.class; end)

# `new` is replaced after the code was made
class Re
  def initialize(n) = @n = n
  attr_reader :n
end
def mk_re(i) = Re.new(i)
p (0...100).sum { |i| mk_re(i).n }
def Re.new(n) = n * 1000
p mk_re(3), (0...50).sum { |i| mk_re(i) }
class << Re
  remove_method :new
end
p mk_re(3).n
class << Re
  def new(n) = super(n + 1)
end
p mk_re(3).n, (0...50).sum { |i| mk_re(i).n }

class << Re
  undef_method :new
end
p (begin; mk_re(3); rescue NoMethodError => e; e.class; end)
class Rp
  def initialize(n) = @n = n
  attr_reader :n
end
def mk_rp(i) = Rp.new(i)
p (0...100).sum { |i| mk_rp(i).n }
Rp.private_class_method :new
p (begin; mk_rp(3); rescue NoMethodError => e; e.class; end)
Rp.public_class_method :new
p mk_rp(3).n

# `initialize` is replaced after the code was made
class Ri
  def initialize(n) = @n = n
  attr_reader :n, :m
end
def mk_ri(i) = Ri.new(i)
p (0...100).sum { |i| mk_ri(i).n }
class Ri
  def initialize(n)
    @m = n
    @n = -n
  end
end
p mk_ri(3).n, mk_ri(3).m, (0...100).sum { |i| mk_ri(i).n }
class Ri
  def initialize = @n = 9
end
p (begin; mk_ri(3); rescue ArgumentError => e; e.message; end)
def mk_ri0 = Ri.new
p (0...50).map { mk_ri0.n }.uniq

# a module with `initialize` is included after the code was made
class Inc; attr_reader :n; end
def mk_inc = Inc.new
p (0...50).map { mk_inc.n }.uniq
module Init
  def initialize = @n = 3
end
class Inc; include Init; end
p (0...50).map { mk_inc.n }.uniq

# `allocate` replaced: `new` does not call it (as CRuby); Class#new replaced: it is called
class Al
  def self.allocate = raise("not called")
  def initialize = @n = 1
  attr_reader :n
end
def mk_al = Al.new
p (0...50).sum { mk_al.n }
class Cn; attr_reader :n; def initialize = @n = 2; end
def mk_cn = Cn.new
p (0...50).sum { mk_cn.n }
class Class
  alias_method :__new, :new
  def new(*a) = a.empty? && self == Cn ? :mine : __new(*a)
end
p mk_cn, (0...50).map { mk_cn }.uniq
class Class
  alias_method :new, :__new
end
p mk_cn.n

# the constant is assigned another class
K = [Pt]
def mk_k(i) = K[0].new(i, 2)
Cst = Pt
def mk_cst(i) = Cst.new(i, 2)
p (0...50).sum { |i| mk_cst(i).sum + mk_k(i).sum }
Object.send(:remove_const, :Cst)
Cst = Pt3
p (begin; mk_cst(1); rescue ArgumentError => e; e.message; end)
K[0] = Pt2
p mk_k(1).class

# `new` in a loop of its own, deep recursion, and a block
def loop_new(n)
  i = 0
  last = nil
  while i < n
    last = Pt.new(i, last ? last.x : 0)
    i += 1
  end
  last
end
p loop_new(2000).sum
def tree(d) = d == 0 ? Pt.new(nil, nil) : Pt.new(tree(d - 1), tree(d - 1))
def count(t) = t.x ? 1 + count(t.x) + count(t.y) : 1
p count(tree(10))
p (0...200).map { |i| Pt.new(i, 1) }.sum(&:sum)

# what `initialize` returns is not the send's value
class Ret
  def initialize(v) = v
end
def mk_ret(i) = Ret.new(i)
p (0...50).map { |i| mk_ret(i).class }.uniq

# a backtrace through `new`
class Deep
  def initialize(n) = n > 40 ? raise("deep #{n}") : (@n = n)
end
def mk_deep(i) = Deep.new(i)
begin
  50.times { |i| mk_deep(i) }
rescue => e
  p e.message, lines(e).first(2)
end
class Loc
  def initialize = @c = caller(0, 2).map { |l| l[/'(.*)'/, 1] }
  attr_reader :c
end
def mk_loc = Loc.new
p (0...50).map { mk_loc.c }.uniq

# the methods change while the frame that makes the objects runs (a loop's body too)
class Live
  def initialize(n) = @n = n
  attr_reader :n
end
def live_new(n)
  r = []
  i = 0
  while i < n
    r << Live.new(i)
    Live.define_singleton_method(:new) { |x| :replaced } if i == n / 2
    i += 1
  end
  r
end
lv = live_new(200)
p lv.count { |x| x == :replaced }, lv[100].n, lv[101]; lv = nil # (a variable keeps its object: GC stress would copy it each time)
class Live2
  def initialize(n) = @n = n
  attr_reader :n
end
def live_init(n)
  r = 0
  i = 0
  while i < n
    r += Live2.new(i).n
    Live2.class_eval { def initialize(n) = @n = -n } if i == n / 2
    i += 1
  end
  r
end
p live_init(200)
class Live3
  def initialize(n) = @n = n
  attr_reader :n
end
module NewToo
  def new(n) = n.to_s
end
def live_ext(n)
  r = []
  i = 0
  while i < n
    r << Live3.new(i)
    Live3.extend(NewToo) if i == n / 2
    i += 1
  end
  r
end
le = live_ext(200)
p le[100].n, le[101], le.count { |x| x.is_a?(String) }; le = nil # (a variable keeps its object: GC stress would copy it each time)

# recursion through `initialize`, to the end of the stack
class Rec
  def initialize(n) = @k = n > 0 ? Rec.new(n - 1) : nil
  def depth = @k ? 1 + @k.depth : 0
end
p Rec.new(500).depth
p (begin; Rec.new(10_000_000); rescue SystemStackError => e; e.class; end)
p Rec.new(300).depth

# objects made in line are collected (a collection is due when the heap's limit is reached)
def churn(n)
  i = 0
  last = nil
  while i < n
    last = Pt.new(i, last ? last.x : 0)
    i += 1
  end
  last.sum
end
before = GC.count
p churn(300_000), GC.count > before

# `initialize` whose frame needs its record (`caller`), under a frame that has none (the
# class is an argument: no helper for a constant makes the record first)
class Full
  def self.itself2 = self
  def initialize(deep) = @c = deep ? caller(0, 3).map { |l| l[/'.*'/] } : nil
  attr_reader :c
end
def warm_full = Full.new(true).c
p (0...200).map { warm_full }.uniq
def mk_full(k, d) = k.new(d)
def outer_full(k, d) = mk_full(k, d).c
p (0...35).map { outer_full(Full, false) }.uniq
p outer_full(Full, true), outer_full(Full, true)
# the method changes in a call just before the send of `new`: nothing but the send's own
# patch point is between
class Live4
  def initialize(n) = @n = n
  attr_reader :n
end
def flip4(i, n) = (Live4.define_singleton_method(:new) { |x| :replaced } if i == n / 2)
def live_seq(n)
  r = []
  i = 0
  while i < n
    flip4(i, n)
    r << Live4.new(i)
    i += 1
  end
  r
end
l4 = live_seq(200)
p l4.count { |x| x == :replaced }, l4[99].n, l4[100]
class Live5
  def initialize(n) = @n = n
  attr_reader :n
end
def flip5(i, n) = (Live5.class_eval { def initialize(n) = @n = -n } if i == n / 2)
def live_seq5(n)
  r = 0
  i = 0
  while i < n
    flip5(i, n)
    r += Live5.new(i).n
    i += 1
  end
  r
end
p live_seq5(200)
class Live6; end
def flip6(i, n) = (Live6.class_eval { def initialize = @n = 7 } if i == n / 2)
def live_seq6(n)
  r = []
  i = 0
  while i < n
    flip6(i, n)
    r << Live6.new.instance_variables.size
    i += 1
  end
  r.sum
end
p live_seq6(200)

# a singleton class has no instances
SC = Object.new.singleton_class
def mk_sc = SC.new
p (0...40).map { begin; mk_sc; rescue TypeError => e; e.class; end }.uniq

# the constant was given another class since the send last ran (its argument raised), and
# the function is compiled then: the cache of the send is of the class before
class CB; def initialize(x) = @x = x; end
class CA
  def self.new(x) = :custom
  def initialize(x) = @x = x
end
def chk_k(x) = x == :raise ? raise("no") : x
KA = CB
KB = CB
KC = CB
KD = CB
def mk_ka(x) = KA.new(chk_k(x))
def mk_kb(x) = KB.new(chk_k(x))
def mk_kc(x) = KC.new(chk_k(x))
def mk_kd(x) = KD.new(chk_k(x))
r = [(0...1).map { |i| mk_ka(i).class }, (0...27).map { |i| mk_kb(i).class }, (0...28).map { |i| mk_kc(i).class }, (0...29).map { |i| mk_kd(i).class }].flatten.uniq
[:KA, :KB, :KC, :KD].each { |k| Object.send(:remove_const, k) }
KA = CA
KB = CA
KC = CA
KD = CA
[:mk_ka, :mk_kb, :mk_kc, :mk_kd].each do |m|
  r << (begin; send(m, :raise); rescue => e; e.message; end)
  r << send(m, 1) << send(m, 2)
end
p r

# parameters that are not simple, and counts that differ, in a function of their own
class Opt2
  def initialize(a, b = a + 1) = (@a = a; @b = b)
  attr_reader :a, :b
end
def mk_opt2(i) = Opt2.new(i, 7)
def mk_opt1(i) = Opt2.new(i)
class Kw1
  def initialize(a, k: 5) = @v = a + k
  attr_reader :v
end
def mk_kw1(i) = Kw1.new(i)
class Rest1
  def initialize(*r) = @r = r
  attr_reader :r
end
def mk_rest1(i) = Rest1.new(i)
class Blk1
  def initialize(a, &b) = @v = b ? b.call(a) : a
  attr_reader :v
end
def mk_blk1(i) = Blk1.new(i)
p (0...40).sum { |i| mk_opt2(i).b + mk_opt1(i).b + mk_kw1(i).v + mk_rest1(i).r.size + mk_blk1(i).v }
class Two
  def initialize(a, b) = @s = [a, b]
  attr_reader :s
end
def mk_few(i) = Two.new(i)
def mk_many(i) = Two.new(i, i, i)
def mk_two(i) = Two.new(i, i)
p (0...40).map { |i| begin; mk_few(i); rescue ArgumentError => e; e.message; end }.uniq
p (0...40).map { |i| begin; mk_many(i); rescue ArgumentError => e; e.message; end }.uniq
p (0...40).sum { |i| mk_two(i).s.sum }

# `initialize` with a large frame, to the end of the stack
class Big
  def initialize(n)
    a0 = n; a1 = a0 + 1; a2 = a1 + 1; a3 = a2 + 1; a4 = a3 + 1; a5 = a4 + 1; a6 = a5 + 1; a7 = a6 + 1; a8 = a7 + 1; a9 = a8 + 1
    b0 = a9 + 1; b1 = b0 + 1; b2 = b1 + 1; b3 = b2 + 1; b4 = b3 + 1; b5 = b4 + 1; b6 = b5 + 1; b7 = b6 + 1; b8 = b7 + 1; b9 = b8 + 1
    @k = n > 0 ? Big.new(n - 1) : nil
    @s = a0 + a1 + a2 + a3 + a4 + a5 + a6 + a7 + a8 + a9 + b0 + b1 + b2 + b3 + b4 + b5 + b6 + b7 + b8 + b9
  end
  attr_reader :s
end
p Big.new(50).s
p (begin; Big.new(10_000_000); rescue SystemStackError => e; e.class; end)
p Big.new(60).s
