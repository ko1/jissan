# Constants in machine code: changed, removed, shadowed, deprecated while the bodies run; one
# method body in several lexical scopes; blocks; and % and / by a power of two.
$VERBOSE = nil
def try
  yield
rescue Exception => e
  "#{e.class}: #{e.message}"
end
INT = 5
FLO = 2.5
SYM = :sym
STR = "string"
ARY = [1, 2, 3]
NON = nil
YES = true
NO = false
BIG = 2**70
def int = INT
def flo = FLO
def use(x) = x * INT + FLO
def objs = [SYM, STR, ARY, NON, YES, NO, BIG, String]
def branch = (YES ? 1 : 0) + (NO ? 2 : 0) + (NON ? 4 : 0) + (INT ? 8 : 0) + (FLO ? 16 : 32) + (INT&.succ || 0)
def index(i) = ARY[i]
def same = STR.equal?(STR) && ARY.equal?(ARY)
100.times { int; flo; use(2); objs; branch; index(1); same }
p int, flo, use(2), objs, branch, index(1), same
# set again, with another class of value each time
[6, 7.5, "s", nil, [1], 2**64, 8, 9, 10].each do |v|
  Object.const_set(:INT, v)
  p [int, try { use(2) }, try { branch }]
  50.times { int; try { use(2) } }
  p int
end
INT = 5
# in the middle of a loop, and by what the loop calls
def loop_set(n)
  s = 0
  i = 0
  while i < n
    s += INT
    Object.const_set(:INT, INT + 1) if i % 40 == 39
    s += INT * 1000
    i += 1
  end
  s
end
p loop_set(200)
INT = 5
# a collection moves what the constants hold
def churn(n) = n.times { "x" * 20 }
200.times { |i| churn(50); raise "moved" unless objs[1] == "string" && ARY[2] == 3 && same }
ARY << 4
p index(3), objs[2]
# removed, then const_missing, then defined again
def gone = GONE
p try { gone }
GONE = 1
50.times { gone }
p gone
Object.send(:remove_const, :GONE)
p try { gone }
def Object.const_missing(n) = "missing #{n}"
50.times { gone }
p gone
GONE = 2
50.times { gone }
p gone
class << Object; remove_method :const_missing; end
Object.send(:remove_const, :GONE)
p try { gone }

# shadowed: a nearer scope, an ancestor, an included module, a superclass's
K = :top
module Outer
  class In
    def k = K
    def self.sk = K
    def blk = [1, 2].map { K }
  end
end
o = Outer::In.new
50.times { o.k; Outer::In.sk; o.blk }
p o.k, Outer::In.sk, o.blk
module Mix; K = :mix; end
Outer::In.include(Mix)
p o.k, Outer::In.sk, o.blk
50.times { o.k; o.blk }
Outer.const_set(:K, :outer)
p o.k, Outer::In.sk, o.blk
50.times { o.k; o.blk }
Outer::In.const_set(:K, :in)
p o.k, Outer::In.sk, o.blk
50.times { o.k; o.blk }
Outer::In.send(:remove_const, :K)
p o.k, o.blk
module Later; end
class Kid; include Later; def z = ZED; end
ZED = 1
z = Kid.new
50.times { z.z }
Later.const_set(:ZED, 1)
p z.z
Later.const_set(:ZED, 2)
p z.z

# one `def` in the scopes of several classes
As = Class.new { const_set(:V, :a) }
Bs = Class.new { const_set(:V, :b) }
V = :main
[As, Bs].each { |c| c.class_eval { def v = V } }
module M1; V = 1; end
module M2; V = 2; end
objs2 = [M1, M2].map do |m|
  m.module_eval "class C; def v = V; def w = [v, V]; def y; yield V; end; end"
  m.const_get(:C).new
end
make = ->(m) { m.const_set(:D, Class.new { define_method(:v) { V } }); m::D.new }
objs2 += [As.new, Bs.new, make.(M1), make.(M2)]
60.times { objs2.each { |x| x.v } }
p objs2.map(&:v)
60.times { objs2[0].w; objs2[1].w }
p objs2[0].w, objs2[1].w, objs2[0].y { |x| [x, V] }, objs2[1].y { |x| [x, V] }
def in_def
  Class.new do
    def deep = V
    const_set(:V, :none)
  end.new
end
ds = 3.times.map { in_def }
60.times { ds.each(&:deep) }
p ds.map(&:deep)
class Reopen
  [1, 2].each do |i|
    klass = Class.new
    const_set(:"R#{i}", klass)
    class << klass
      W = 0 unless const_defined?(:W)
      def w = W
    end
  end
end
60.times { Reopen::R1.w; Reopen::R2.w }
Reopen::R2.singleton_class.const_set(:W, 7)
p Reopen::R1.w, Reopen::R2.w
# the scope of a block given to instance_eval / class_eval stays its own
pr = proc { V }
60.times { pr.call; M1.instance_eval(&pr); M2.class_eval(&pr) }
p pr.call, M1.instance_eval(&pr), M2.class_exec(&pr)
# called by machine code, with a constant only there
def outer_call(n)
  s = 0
  i = 0
  while i < n
    s += inner_const(i)
    i += 1
  end
  s
end
STEP = 3
def inner_const(i) = i * STEP
p outer_call(100)
STEP = 4
p outer_call(100)

# deprecated: every read would warn from then on (Warning[:deprecated] is off)
DEP = 1
def dep = DEP
50.times { dep }
Object.deprecate_constant(:DEP)
p dep
Object.send(:remove_const, :DEP)
DEP = 9
p dep

# % and / by powers of two (and others)
NUMS = [0, 1, -1, 7, 8, -8, 9, -9, 1000, -1000, 2**40 + 3, -2**40 - 3, 2**61, -2**61, 2**62 - 1, -2**62, 2**62, -2**63 - 5, 7.5, -7.5]
def mods(x) = [x % 1, x % 2, x % 8, x % 64, x % 4611686018427387904, x % 2305843009213693952, x % 3, x % 10, x % -8, x % -1]
def divs(x) = [x / 1, x / 2, x / 8, x / 64, x / 4611686018427387904, x / 2305843009213693952, x / 3, x / 10, x / -8, x / -1]
def mod0(x) = x % 0
def div0(x) = x / 0
100.times { |i| mods(i - 50); divs(i - 50) }
NUMS.each { |x| p mods(x), divs(x) }
p try { mod0(5) }, try { div0(-5) }
class Integer
  alias old_mod %
  def %(o) = o == 8 ? :eight : old_mod(o)
end
p mods(100)

# a constant read in a loop and used only after it, as the loop's own body is left
LEN = 12
RAT = 1.5
OBJ = "obj"
def after_loop(n)
  i = 0
  a = b = c = nil
  while i < n
    a = LEN
    b = RAT
    c = OBJ
    i += 1
    break if i == 90
  end
  [a, b, c, i]
end
p after_loop(100), after_loop(50), after_loop(0)
j = 0
k = l = nil
while j < 100
  k = LEN
  l = OBJ
  j += 1
end
p k, l
