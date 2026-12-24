# Three small differences.
#   yield("ab", k: 1) to a block made by &:foo passes the keyword as a keyword: ["ab", 1]
#     actual (garuby 766e19c): ArgumentError (wrong number of arguments (given 1, expected 0))
#   Rational#div / % / divmod / remainder with 0.0: ZeroDivisionError
#     actual: FloatDomainError (Infinity)
#   a.map! { a.clear; 9 } stores the block's value at the index even if the block emptied the Array: [9]
#     actual: []
class String; def foo(k: 0) = [self, k]; def bar(*a) = a; end
def y1 = yield("ab", k: 1)
def y2 = yield("ab", 3)
def t; yield; rescue Exception => e; "#{e.class}: #{e.message}"; end
r = nil
1000.times do |i|
  r = [y1(&:foo), y2(&:bar), :foo.to_proc.call("cd", k: i % 3),
       t { 5r.div(0.0) }, t { (1/2r) % 0.0 }, t { 5r.divmod(0.0) }, t { 5r.remainder(0.0) }, t { 5r.div(0) }, 5r.div(2.0), 7r % 2.5,
       (a = [1, 2, 3]; a.map! { a.clear; 9 }; a), (b = [1, 2, 3]; b.collect! { |x| x == 1 ? (b.pop; b.pop; 5) : 6 }; b)]
end
p r
