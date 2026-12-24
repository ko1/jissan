# `$~`, `throw` and `cause` through inlined blocks (docs/jit-inline.md 8, 9): the method that
# the block is in has the `$~` of both, a method that yields has its own; a `throw` leaves the
# frames that an exit made.
class Y
  def up(n)
    i = 0
    while i < n
      yield i
      i += 1
    end
    $~ && $~[0]
  end
  def own(n)
    "own9" =~ /\d/
    i = 0
    while i < n
      yield i
      i += 1
    end
    $~[0]
  end
end
Y0 = Y.new
def ea(l) = (l.each { |s| s =~ /b(.)/ if s.size > 2 }; [$~ && $~[0], $1])
def ma(l) = (r = l.map { |s| s.size > 2 ? (s =~ /b(.)/; $1) : s }; [r, $~ && $~[0]])
def ti(n) = (n.times { |i| "x#{i}y" =~ /\d+/ if i > 3 }; $~ && $~[0])
def yi(n) = (a = Y0.up(n) { |i| "x#{i}y" =~ /\d+/ if i > 3 }; [a, $~ && $~[0]])
def yo(n) = (a = Y0.own(n) { |i| "x#{i}y" =~ /\d+/ if i > 3 }; [a, $~ && $~[0]])
def bf(l) = ("zz7" =~ /\d/; r = l.map { |s| s.size > 2 ? $~[0] : s }; [r, $~[0]])
def ne(l) = (l.each { |s| 2.times { |i| s =~ /b(.)/ if s.size > 2 && i == 1 } }; $~ && $1)
100.times { ea(["a"]); ma(["a"]); ti(2); yi(2); yo(2); bf(["a"]); ne(["a"]) }
p ea(["a"]), ea(["a", "abc", "d"]), ma(["a", "abd", "xbz", "e"]), ti(2), ti(7), yi(2), yi(7), yo(2), yo(7)
p bf(["a", "abc"]), ne(["a", "abq", "r"]), ea(["a"])

def th(l, at) = catch(:t) { l.each { |x| throw :t, [:got, x] if x == at }; :none }
def thm(l, at)
  s = []
  r = catch(:t) do
    l.map { |x| begin; throw :t, x if x == at; x; ensure; s << x if x == at; end }
  end
  [r, s]
end
def thy(n, at) = catch(:t) { Y0.up(n) { |i| throw :t, i if i == at }; :none }
def thn(n, at) = catch(:t) { n.times { |i| [i].each { |j| throw :t, [i, j] if j == at } }; :none }
def thu(l) = l.each { |x| throw :nobody, x if x == 3 }
100.times { th([1], 9); thm([1], 9); thy(2, 9); thn(2, 9); thu([1]) }
p th([1, 2, 3], 2), th([1], 2), thm([1, 2, 3], 2), thy(5, 3), thn(5, 3), thn(2, 3)
p (thu([1, 3]) rescue [$!.class, $!.message])
def out(l) = catch(:t) { inn(l); :none }
def inn(l) = l.each { |x| throw :t, x if x == 3 }
100.times { out([1]) }
p out([1, 3]), out([1])

def ca(l) = l.map { |x| begin; Integer(x); rescue; raise ArgumentError, "wrap" if x.is_a?(String); end }
def ca1(l) = l.map { |x| x + 1 }
def ca2(l) = (begin; raise "first"; rescue; l.map { |x| x + 1 }; end)
100.times { ca([1]); ca1([1]); ca2([1]) }
p (ca([1, "z"]) rescue [$!.class, $!.cause.class]), (ca1([nil]) rescue $!.cause), (ca2([nil]) rescue [$!.class, $!.cause.message])
