# One function in several lexical scopes, called by machine code: `class m::C` in a loop makes the
# same `def` again for another module, whose constants are others.
module M1; class C; V = :one; N = 1; end; end
module M2; class C; V = :two; N = 2; end; end
module M3; class C; V = :three; N = 3; end; end
[M1, M2, M3].each do |m|
  class m::C
    def v = V
    def n(x) = x + N
    def y; yield V; end
    def w = around { V }
    def around = yield
    def both = [around { V }, y { |x| [x, V, N] }]
    def deep = around { around { V } }
    def loop_n(k)
      s = 0
      i = 0
      while i < k
        s += N
        i += 1
      end
      s
    end
    def self.s = V
  end
end
def call1(o) = o.v
def call2(o) = o.v
def call3(o) = o.v
def add1(o, x) = o.n(x)
def add2(o, x) = o.n(x)
def w1(o) = o.w
def w2(o) = o.w
def d2(o) = o.deep
a, b, c = M1::C.new, M2::C.new, M3::C.new
# the body is made for the first scope and called from machine code; then the second comes
100.times { call1(a); add1(a, 1); w1(a) }
p call1(a), add1(a, 10), w1(a)
100.times { |i| r = [call2(b), add2(b, 10), w2(b)]; r == [:two, 12, :two] or raise "#{i} #{r}" }
p call2(b), add2(b, 10), w2(b), call1(a), add1(a, 10), w1(a)
100.times { |i| r = [call3(c), d2(c), c.both]; r == [:three, :three, [:three, [:three, :three, 3]]] or raise "#{i} #{r}" }
p d2(a), d2(b), a.both, b.both, c.both
100.times { [a, b, c].each { |o| o.both; o.deep; o.v; o.n(1) } }
p [a, b, c].map { |o| [o.v, o.n(0), o.w, o.both, o.deep, o.loop_n(100), o.class.s] }
# blocks of several scopes yielded to by one method
def each_of(x) = yield(x)
blocks = [M1, M2].map do |m|
  class m::C
    def self.blk(k)
      s = []
      i = 0
      while i < k
        s << each_of(i) { |j| [V, j] }.first
        i += 1
      end
      s.uniq
    end
    def self.each_of(x) = yield(x)
  end
  m::C
end
p blocks[0].blk(100), blocks[1].blk(100), blocks[0].blk(100)
40.times { blocks.each { |k| k.blk(3) } }
p blocks[1].blk(50), blocks[0].blk(50)
# only one of them changes
M2::C.send(:remove_const, :V)
M2::C::V = :new
p [a, b, c].map(&:v), [a, b, c].map(&:w), blocks[1].blk(5)

# a class or a module, made where the constant is looked for first
KLASS = 5
module Out
  def self.k = KLASS
  def self.b = [1].map { KLASS }[0]
end
100.times { Out.k; Out.b }
module Out; class KLASS; end; end
p Out.k, Out.b
module Out2
  def self.k = MODU
end
MODU = 6
100.times { Out2.k }
module Out2; module MODU; end; end
p Out2.k
