# A Range of objects goes from one to the next by succ.
#   (V.new(1)..V.new(4)).to_a  actual (garuby 8554ab9): TypeError (can't iterate from V)   expected: [V1, V2, V3, V4]
class V; include Comparable; attr_reader :n; def initialize(n) = @n = n; def <=>(o) = o.is_a?(V) ? n <=> o.n : nil; def succ = V.new(n + 1); def inspect = "V#{n}"; def hash = n.hash; def eql?(o) = n == o.n; def +(k) = V.new(n + k); end
def t(l) = puts("#{l}: #{(begin; yield; rescue Exception => e; "raised #{e.class}: #{e.message}"; end).inspect}")
r = V.new(1)..V.new(4); x = V.new(1)...V.new(4); inf = V.new(1)..nil
{ incl: r, excl: x, empty: V.new(3)..V.new(1), one: V.new(2)..V.new(2) }.each do |k, q|
  t("#{k} each") { a = []; q.each { a << _1 }; a }
  t("#{k} each value") { q.each { }.equal?(q) }
  t("#{k} to_a") { q.to_a }
  t("#{k} map") { q.map { _1.n } }
  t("#{k} enum") { e = q.each; [e.next, e.size] }
  t("#{k} each_slice") { q.each_slice(2).to_a }
  t("#{k} each_with_index") { q.each_with_index.map { |a, i| [a, i] } }
  t("#{k} first") { [q.first, q.first(2)] }
  t("#{k} last") { [q.last, q.last(2)] }
  t("#{k} min max") { [q.min, q.max, q.minmax] }
  t("#{k} min max block") { [q.min { |a, b| a <=> b }, q.max { |a, b| a <=> b }] }
  t("#{k} min max n") { [q.min(2), q.max(2)] }
  t("#{k} step") { a = []; q.step(2) { a << _1 }; a }
  t("#{k} % ") { (q % 2).to_a }
  t("#{k} size") { q.size }
  t("#{k} count") { q.count }
  t("#{k} include?") { [q.include?(V.new(2)), q === V.new(4), q.cover?(V.new(9))] }
  t("#{k} reverse_each") { a = []; q.reverse_each { a << _1 }; a }
  t("#{k} splat") { [*q] }
  t("#{k} for") { a = []; for v in q; a << v; end; a }
  t("#{k} select reject inject") { [q.select { _1.n.odd? }, q.reject { _1.n.odd? }, q.inject { |a, b| V.new(a.n + b.n) }] }
  t("#{k} zip group_by to_h") { [q.zip(q), q.group_by { _1.n % 2 }, q.to_h { [_1.n, 1] }] }
  t("#{k} sort_by find sum") { [q.sort_by { -_1.n }, q.find { _1.n > 1 }, q.sum { _1.n }, q.to_set.size] }
  t("#{k} each_entry each_cons") { [q.each_cons(2).to_a, q.partition { _1.n < 3 }, q.lazy.map { _1.n }.first(2)] }
end
t("endless") { a = []; inf.each { a << _1; break :b if a.size > 3 }.then { [_1, a] } }
t("endless first") { inf.first(3) }
t("endless lazy") { inf.lazy.map { _1.n * 2 }.first(3) }
t("beginless") { (nil..V.new(1)).each { } }
t("no succ") { (Object.new.then { |o| def o.<=>(x) = 0; o..o }).each { } }
t("float") { (1.0..2.0).each { } }
t("float to_a") { (1.0..2.0).to_a }
t("break") { r.each { break 7 } }
t("raise in succ") { q = Class.new(V) { def succ = raise("no") }; (q.new(1)..q.new(2)).each { } }
t("symbols") { (:a..:e).to_a }
t("symbols each") { a = []; (:a...:d).each { a << _1 }; a }
# (a Bignum step goes by `+`: an endless loop if it goes by succ)
t("endless String, Bignum step") { a = []; [(("a"..).step(2**70) { a << _1 } rescue $!.class), a] }
t("endless Symbol, Bignum step") { a = []; [((:a..).step(2**70) { a << _1 } rescue $!.class), a] }
t("endless String") { a = []; ("y"..).each { a << _1; break if a.size > 3 }; a }
t("String, Bignum step") { ("a".."c").step(2**70) { } }
