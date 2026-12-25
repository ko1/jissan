# A call site remembers that there is no method: until one is defined, included, undefined, ...
class M
  def method_missing(n, *a, k: 0, &b) = n == :none ? super : [n, a, k, b&.call]
  def respond_to_missing?(n, p = false) = n != :none || super
end

def call(o) = [o.a, o.a(1), o.a(1, k: 2), o.a { 3 }, o.a(*[1, 2]), o.send(:a, 4), o.a(&proc { 5 })]
def one(o) = o.b
def vcall = c
def dflt(o)
  o.none
rescue NoMethodError => e
  e.message
end

m = M.new
3.times { p call(m), one(m), dflt(m) }
p m.respond_to?(:zork), m.respond_to?(:none)

# defined later, at each place a lookup goes to
class M
  def b = :own
end
p one(m)
class M
  undef_method :b
end
p one(m)
class N < M; end
n = N.new
2.times { p one(n) }
module Late
  def b = :late
end
N.include(Late)
p one(n), one(m)
def n.b = :single
p one(n), one(N.new)

# another class at the same site; no `method_missing` of its own
2.times do
  [m, n, Object.new].each do |o|
    p one(o)
  rescue NoMethodError => e
    puts e.message.sub(/0x\h+/, "XX")
  end
end

# a bare name
3.times do
  vcall
rescue NameError => e
  p e.class, e.message
end
def self.c = :defined
p vcall

# the program's `method_missing` replaced, private, by define_method, raising, given `return` and `break`
class M
  def method_missing(n, ...) = [:two, n, __method__, block_given?]
end
2.times { p m.x, m.x { }, one(m) }
class Prv
  private def pv = 1
  define_method(:method_missing) { |n, *a| [:bm, n, a] }
end
2.times { p Prv.new.pv, Prv.new.qq(1) }
class Yld
  def method_missing(n) = yield(n)
end
def ret(y) = y.go { |x| return [:ret, x] }
2.times { p ret(Yld.new), Yld.new.go { |x| break [:brk, x] }, Yld.new.go { |x| next x } }
class Rse
  def method_missing(n) = raise(ArgumentError, n.to_s)
end
2.times do
  Rse.new.zz
rescue ArgumentError => e
  p e.message, e.backtrace.size, e.backtrace_locations.first.label
end

# many arguments, deep
def deep(o, n) = n == 0 ? o.end_of_it : deep(o, n - 1)
class Deep
  def method_missing(n, *a) = [n, a.sum]
end
p deep(Deep.new, 500), Deep.new.many(*(1..200).to_a)
