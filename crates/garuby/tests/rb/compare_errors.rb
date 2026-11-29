class C; include Enumerable; def initialize(*a); @a = a; end; def each; @a.each { |x| yield x }; end; end
def t; r = yield; puts "ok #{r.inspect}"; rescue => e; puts "#{e.class}: #{e.message}"; end
p 5.clamp(..3), 5.clamp(7..), 5.clamp(1..9), 2.5.clamp(1, 2), 1.between?(1, 1)
t { 1.clamp(1...3) }
t { C.new(1, nil).min }
t { C.new(nil, 1).min }
t { C.new(1, :a).max }
t { C.new(1, "a").min }
t { C.new("a", 1).max }
t { C.new(1, 2.5, Object.new).max }
t { C.new(1, Object.new).min }
t { C.new(Object.new, 1).max }
t { C.new(1, 2).min { nil } }
t { C.new(1, 2).max { nil } }
t { C.new(1, 2).min { "x" } }
t { C.new(1, nil).minmax }
t { C.new(1, nil).sort }
t { C.new(1, 2).sort { nil } }
t { C.new(1, nil).min_by { |x| x } }
t { C.new(1, nil).max_by { |x| x } }
t { C.new(1, nil).sort_by { |x| x } }
t { C.new(1, "a").sort_by { |x| x } }
t { C.new(1, "a").min(1) }
t { C.new(1, nil).minmax_by { |x| x } }
t { [1, nil].sort }
t { [Object.new, 1].max }
t { [1, nil].minmax }
t { 1.clamp(nil, 2) }
t { 1.clamp(3, 2) }
t { 1.between?(nil, 2) }
t { 1 < nil }
t { 1.5 < "a" }
t { "a" < 1 }
t { Object.new.extend(Comparable) < 1 }
p Integer <=> Comparable, Comparable <=> Integer, Integer <=> Numeric, Numeric <=> Integer, Integer <=> Integer, String <=> Integer, Integer <=> 3, Comparable <=> Comparable, Numeric <=> Comparable, Comparable <=> Kernel
p Integer < Comparable, Integer <= Integer, Comparable > Integer, String < Integer, Integer.<(Kernel)
p Integer.ancestors, Float.ancestors
p 1.between?(0,2), 5.clamp(1,3), 2.5.clamp(1,2), 1.5.between?(1,2)
p 3 < 4, 3 == 3, 3 != 4, 1.0 < 2
class Integer; def <(o); :redef; end; end
p 3 < 4
module M; def +(o); :m; end; def ==(o); :eq; end; end
module N; def -(o); :n; end; end
p 1 + 2, 1 != 2
Integer.prepend M
p 1 + 2, 1 != 2, 1 == 1
class Numeric; prepend N; end
p 5 - 1
class Foo; end
class Foo; include M; end
p Foo.new + 1
Comparable.prepend(Module.new { def <(o) = :cmpl })
p 1 < 2, "a" < "b"
