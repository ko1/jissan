# The places where GARUBY_GC_STRESS_CALLS collects (docs/gc.md "Validation"), each with heap
# values held around it: a callee that allocates nothing, a conversion of what needs none.
def t; yield; rescue Exception => e; puts "#{e.class}: #{e.message}"; end
def same(x) = x
def two(x, y) = [y, x]
def blk(x) = yield(x)
class Key
  attr_reader :s
  def initialize(s) = @s = s
  def hash = 1
  def eql?(o) = s == o.s
  def ==(o) = o.is_a?(Key) && s == o.s
  def <=>(o) = s <=> o.s
  def to_s = s
  def to_str = s
  def to_ary = nil
  def to_a = nil
  def coerce(n) = [n, s.size]
end
class Num; def to_int = 2; def to_f = 1.5; end

# a call into a function, a builtin, an attribute, a block; from Rust (`map`, `send`)
p same("ab" + "c").size, two("x" * 3, [1.5 + 2.25]), blk("q" + "r") { |v| v + v }
p ["a" + "b", [1], 2.5 + 0.125].map { |v| same(v) }, Key.new("k" + "1").s, Key.new("z").send(:s)
p [[3, "c" + "d"], [1, "a" + "b"]].sort_by { |a, _| a }, %w[b a c].sort { |x, y| y <=> x }
m = "str".method(:+)
p m.call("ing"), [1, 2].each_slice(1).map { |a| a + ["x" + "y"] }

# hash / eql? of a key that is no builtin, and of the builtin kinds
h = { Key.new("a" + "b") => "v" + "1", "s" + "t" => [1.25 + 1.5], 2.0**70 => :big, [1, "x" + "y"] => 3 }
p h[Key.new("ab")], h["st"], h[2.0**70], h[[1, "xy"]], h.key?(Key.new("zz")), h.delete(Key.new("ab")), h.size
h[Key.new("c" + "d")] = "w" + "2"
p h.fetch(Key.new("cd")), h.to_a.last.last, [Key.new("a"), Key.new("a")].uniq.size

# conversions: of what needs none, of what has the method, of what has none
t { p "abcdef"[1, 2], "abcdef"[Num.new, Num.new], [10, 20, 30, 40].first(Num.new), [10, 20, 30, 40].last(Num.new) }
t { p "x" + Key.new("y" + "z"), ["a", Key.new("b" + "c"), :d, 1.5 + 0.25].join("-"), "#{Key.new("i" + "j")}!" }
t { p Math.sqrt(Num.new), Math.hypot(3, 4.0), Integer.sqrt(Num.new), "%05.1f|%s" % [Num.new, Key.new("f" + "g")] }
t { p [Key.new("b"), Key.new("a" + "a")].max.s, [Key.new("b"), Key.new("a")].sort.map(&:s), [1.5 + 1, 2] <=> [2.5, "x"] }
t { p [Key.new("p")] == [Key.new("p")], [["a" + "b"]].include?(["ab"]), ["u" + "v"].index("uv"), 5 + Key.new("abc") }
t { p "abc"[Object.new] }
t { p [1, 2].first("x" + "y") }

# to_ary / to_a that give nil: a block's one argument, a splat, a multiple assignment
p [Key.new("m" + "n")].map { |a, b| [a.s, b] }, blk(Key.new("o")) { |a, b| [a.s, b] }
a, b = Key.new("r" + "s")
p a.s, b, two(*Key.new("t"), "u" + "v").map { |v| v.to_s }
x, *y = *["e" + "f", 1.5 + 2, [nil]]
p x, y

# the hooks
class Base; def self.inherited(k) = (@subs ||= []) << k.name.to_s + "!"; def self.subs = @subs; end
class Sub1 < Base; end
class Sub2 < Base; def self.method_added(n) = (@added ||= []) << n.to_s; def f; end; def self.added = @added; end
p Base.subs, Sub2.added

# An argument that was not given is no register of the call: what an earlier call left there.
t { p(/a/.match?("c" + "at", 1)) }
t { p(/a/.match?) }
t { p(/a/.match?("a", 0, 1)) }
t { p(/a/.match) }
t { p "c" + "at", "cat".match? }
t { p "cat".match }
t { p [1, "x" + "y"].send(:[]) }
t { p [1, 2].slice }
t { p [1, 2].send(:[], 0, 1, 2) }
t { p ["u" + "v"].fetch }
t { p [1, 2].insert }
t { p "ab".center }
t { p "ab".ljust }
t { p "ab".rjust(1, "x", "y") }
t { p "ab".byteslice }

# The value of an assignment builtin is read again after the store.
t { p(Thread.current[:gc_root_tools] = "t" + "v") }
