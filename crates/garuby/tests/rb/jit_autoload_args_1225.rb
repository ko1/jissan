# Hot code that reads a constant while an autoload is put nearer, a value of the heap kept while its file runs,
# and marked Hashes through `send(*a)` (docs/autoload.md 4, docs/ruby2_keywords.md 1).
module Kernel
  alias __require require
  def require(n) = SRC.key?(n) ? (eval(SRC[n], TOPLEVEL_BINDING); true) : __require(n)
end
SRC = {}
AA = "outer".dup
module Ns
  def self.get(n)
    s = 0
    i = 0
    while i < n
      s += AA.size
      i += 1
    end
    [s, AA]
  end
  def self.blk = [1, 2].map { |x| [x, AA] }
end
p Ns.get(100), Ns.get(100), Ns.blk
SRC["f1"] = 'Ns::AA = "inn" + "er!"; GC.start; Array.new(3000) { "x" * 9 }; $in = [Ns::AA, Ns.get(50), Ns.blk]; GC.start; Ns::AA << "?"'
Ns.autoload(:AA, "f1")
p Ns.get(3), $in, Ns.get(100), Ns.blk
Ns.send(:remove_const, :AA)
p Ns.get(100)
SRC["f2"] = 'Ns::AA = [1] * 3; raise "x" if ($n = $n.to_i + 1) < 3'
Ns.autoload(:AA, "f2")
4.times { p((Ns.get(40) rescue $!.message)) }
Ns.send(:remove_const, :AA)
Ns.autoload(:AA, "f3")
SRC["f3"] = "$tried = $tried.to_i + 1"
p Ns.get(40), $tried, Ns.autoload?(:AA)

# compiled while the entry is there and before the constant is read
XL = :outer
module Lz; def self.f(i) = i < 100 ? 0 : XL; end
SRC["f4"] = "Lz::XL = :near"
Lz.autoload(:XL, "f4")
p (0..105).map { |i| Lz.f(i) }.uniq
class Sender
  def two(a, b) = b
  def kws(a, h: 0) = [a, h]
  def one(a) = a
  ruby2_keywords def keep(*a) = a
  def run(a, n)
    r = nil
    i = 0
    while i < n
      r = send(*a)
      i += 1
    end
    r
  end
end
o = Sender.new
x = [:two, 1, { h: 2 }]
p o.run(x, 100), o.run(x, 100).equal?(x[2])
y = [:two, *o.keep(1, h: 2)]
r = o.run(y, 100)
p r, r.equal?(y[2]), Hash.ruby2_keywords_hash?(r), Hash.ruby2_keywords_hash?(y[2])
z = [:kws, *o.keep(1, h: 2)]
p o.run(z, 100), o.run([:one, *o.keep], 0), o.run([:kws, *o.keep(5)], 50)
p((o.run([:two, *o.keep(h: 1)], 5) rescue $!.message))
