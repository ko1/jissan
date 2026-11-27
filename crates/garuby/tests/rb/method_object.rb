# Object#method and Method / UnboundMethod.
class O
  def foo(a, b = 1, *c, d, e:, f: 2, **g, &h); end
  def bar; :bar; end
  def self.cm(x); x + 1; end
  def method_missing(n, *a) = n == :mm ? [:mm, a] : super
  def respond_to_missing?(n, all) = n == :mm || super
  private def priv(x) = x * 2
  def anon(*, **, &) = 1
  def fwd(...) = 1
  def opt1(a = 1) = a
  def kw(k: 1) = k
  def blk = yield(3)
end
class P < O; end
o = O.new
# (the path of the file is as the program was given it: compared, not shown)
def show(m, text, line) = p(m.inspect == "#<Method: #{text} #{__FILE__}:#{line}>" ? [text, line] : m.inspect)
show o.method(:foo), "O#foo(a, b=..., *c, d, e:, f: ..., **g, &h)", 3
show o.method(:bar), "O#bar()", 4
show O.method(:cm), "O.cm(x)", 5
show P.new.method(:bar), "P(O)#bar()", 4
show o.method(:anon), "O#anon(...)", 9
show o.method(:fwd), "O#fwd(...)", 10
show o.method(:opt1), "O#opt1(a=...)", 11
show o.method("bar"), "O#bar()", 4
p 1.method(:+), [].method(:push), o.method(:mm)
p [o.method(:foo).arity, o.method(:bar).arity, o.method(:opt1).arity, o.method(:kw).arity, 1.method(:+).arity, [].method(:push).arity, o.method(:mm).arity]

# call / [] / ===, whatever the visibility; keywords and a block pass through.
p o.method(:priv).call(4), o.method(:priv)[5], o.method(:priv) === 6
p O.method(:cm).call(1), o.method(:kw).call(k: 7), o.method(:kw).call, o.method(:blk).call { |x| x * 10 }
p o.method(:mm).call(1, 2)
begin
  o.method(:nothing)
rescue NameError => e
  p e.class, e.message
end
begin
  1.method(:nothing)
rescue NameError => e
  p e.message
end
begin
  o.method(:bar).call(1)
rescue ArgumentError => e
  p e.message
end

m = 2.method(:+)
p m.name, m.owner, m.receiver, m == 2.method(:+), m == 3.method(:+), m == 2.method(:-)
p [1, 2].map(&3.method(:*))
pr = m.to_proc
p pr.lambda?, pr.call(10)
def top(x) = x
p method(:top).call(9), method(:top).owner

# The entry found when the Method was made: a later definition does not change it.
class O; def later = 1; end
lm = o.method(:later)
class O; def later = 2; end
p lm.call, o.method(:later).call

# UnboundMethod
um = m.unbind
p um, um.name, um.owner, um.bind(5).call(1)
ub = o.method(:bar).unbind
p ub.bind(P.new).call
begin
  ub.bind(1)
rescue TypeError => e
  p e.message
end

# As Optcarrot hands them around: memory handlers in an Array, `[]` / `[]=` of an Array.
class Mem
  def initialize
    @ram = [0] * 8
    @fetch = []
    @store = []
    @peeks = {}
    add(0..3, @ram.method(:[]), @ram.method(:[]=))
    add(4..7, method(:peek_hi), nil)
  end
  def self.poke_nop(_a, _d); end
  def peek_hi(addr) = addr * 100
  def add(range, peek, poke)
    peek = @peeks[peek] ||= peek
    range.each do |a|
      @fetch[a] = peek
      @store[a] = poke || Mem.method(:poke_nop)
    end
  end
  def fetch(addr) = @fetch[addr][addr]
  def store(addr, v) = @store[addr][addr, v]
end
mem = Mem.new
mem.store(1, 42)
mem.store(5, 9)
p (0..7).map { |i| mem.fetch(i) }

# &obj of an object with to_proc
class ToP; def to_proc = proc { |x| x + 100 }; end
p [1, 2].map(&ToP.new)
begin
  [1].map(&Object.new)
rescue TypeError => e
  p e.message
end
class BadP; def to_proc = 1; end
begin
  [1].map(&BadP.new)
rescue TypeError => e
  p e.class # (the message is "into Proc" in master, "to Proc" in 4.0.10)
end

# Many Methods alive across collections.
ms = (1..2000).map { |i| i.method(:+) }
p ms.sum { |x| x.call(1) }, ms[1999].receiver
