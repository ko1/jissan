# The values of one yield reach a block as they were yielded (Enumerator#each, map, all? with a
# block...) or packed into one Array (to_a, select, each_with_index...), as CRuby's enum.c.
def t(label)
  r = yield
  puts "#{label}: #{r.inspect}"
rescue => e
  puts "#{label}: #{e.class} #{e.message}"
end

e = Enumerator.new { |y| y.yield 1, 2; y.yield [3, 4]; y.yield 5; y.yield; y.yield 6, 7 }
# (A yield of no values: select, min_by... yield nothing to `|*a|` in CRuby, nil here; not tested.)
e2 = Enumerator.new { |y| y.yield 1, 2; y.yield [3, 4]; y.yield 5 }
t("each|x|") { a = []; e.each { |x| a << x }; a }
t("each|x,y|") { a = []; e.each { |x, y| a << [x, y] }; a }
t("each|*a|") { a = []; e.each { |*x| a << x }; a }
t("map|x|") { e.map { |x| x } }
t("map|*a|") { e.map { |*x| x } }
t("map lambda*") { e.map(&->(*x) { x }) }
t("map lambda1") { e.map(&->(x) { x }) }
t("to_a") { e.to_a }
t("select") { e.select { |x| true } }
t("reject") { e.reject { |x| false } }
t("first") { [e.first, e.first(3)] }
t("min_by") { a = []; e2.min_by { |*x| a << x; 0 }; a }
t("each_with_index") { a = []; e.each_with_index { |*x| a << x }; a }
t("with_index") { a = []; e.with_index(1) { |*x| a << x }; a }
t("each_with_object") { e.each_with_object([]) { |x, o| o << x } }
t("each_slice") { e.each_slice(2).to_a }
t("each_cons") { e.each_cons(2).first(2) }
t("include?") { [e.include?([1, 2]), e.include?(1)] }
t("count") { [e.count, e.count([1, 2]), e.count { |x| x == 1 }] }
t("inject") { e.inject([]) { |s, x| s << x } }
t("tally") { e.tally }
t("group_by") { e.group_by { |x| x.class } }
t("partition") { e.partition { |x| x.is_a?(Array) } }
t("sort_by") { a = []; e2.sort_by { |*x| a << x; 0 }; a }
t("uniq") { a = []; [e.uniq { |*x| a << x; x }, a] }
t("flat_map") { e.flat_map { |*x| x } }
t("filter_map") { e.filter_map { |x| x } }
t("any? all? none? one?") { a = []; [e.any? { |*x| a << x; false }, e.all? { |x| x }, e.none? { |x| x == 9 }, e.one? { |x| x == 5 }, a] }
t("find find_index") { [e.find { |x| x == [6, 7] }, e.find_index { |x| x == 6 }] }
t("take_while drop_while") { [e.take_while { |x| x }, e.drop_while { |x| x }] }
t("zip") { e.zip([1, 2, 3, 4, 5]) }
t("compact") { e.compact }
t("to_set") { e.to_set.to_a }
t("chunk_while") { e.chunk_while { |a, b| a.class == b.class }.to_a }
t("next") { x = e.dup; [x.next, x.next, x.next, x.next, x.next] }
t("next_values") { x = e.dup; [x.next_values, x.next_values, x.next_values, x.next_values] }
t("to_h") { Enumerator.new { |y| y.yield 1, 2; y.yield [3, 4] }.to_h }
t("sum") { Enumerator.new { |y| y.yield 1, 2; y.yield 3 }.sum { |*a| a.size } }
t("lazy.map") { e.lazy.map { |*x| x }.to_a }
t("lazy.select") { e.lazy.select { |*x| true }.to_a }
t("ewi.map") { [5, 6].each_with_index.map { _1 } }
t("ewi.map it") { [5, 6].each_with_index.map { it } }
t("ewi.to_a") { [5, 6].each_with_index.to_a }
t("ewi.with_index") { [5, 6].each_with_index.with_index.to_a }
t("ewi.find") { [5, 6].each_with_index.find { |x| x == 6 } }
t("ewi.lazy.map") { [5, 6].each_with_index.lazy.map { |x| x }.to_a }
t("ewi.chain") { [5, 6].each_with_index.chain([1]).map { |x| x } }
t("ewo.map") { [5, 6].each.with_object(:o).map { |x| x } }
t("ewi.each_with_index ret") { [5, 6].each.each_with_index { } }
t("lazy each_with_index") { a = []; [[5, 6].lazy.each_with_index { |*x| a << x }, a] }
t("hash") { [{a: 1}.each.map { |x| x }, {a: 1}.each.next, {a: 1}.each_with_index.map { |x| x }] }
t("hash sum") { {a: 1, b: 2}.sum([]) }

o = Object.new
class << o
  include Enumerable
  def each; yield 1; yield 2, 3; yield; yield [4, 5]; yield 6; end
end
t("custom map") { o.map { |x| x } }
t("custom to_a") { o.to_a }
t("custom select") { o.select { |x| x } }
t("custom any?") { a = []; o.any? { |*x| a << x; false }; a }
t("custom each_entry") { o.each_entry.to_a }

c = [1].each + [2, 3]
z = Enumerator.product([1, 2], [3])
t("chain each_with_object") { c.each_with_object([]) { |x, m| m << x } }
t("chain each_with_index") { [c.each_with_index.to_a, c.with_object(0).to_a] }
t("chain with_index") { c.with_index { } }
t("product each_with_index") { z.each_with_index.to_a }
t("product with_object") { z.with_object(0) { } }
t("product each") { [z.each.class, z.each.with_index.to_a] }
t("produce") { Enumerator.produce(1) { _1 + 1 }.inspect.sub(/0x\h+/, "XX") }
t("lazy next result") do
  l = [1, 2].lazy.map { _1 * 2 }
  l.next
  l.next
  begin
    l.next
  rescue StopIteration => x
    x.result
  end
end
t("lazy ewi.map") { [5, 6].lazy.each_with_index.map { |x| x }.to_a }
t("lazy to_enum ewi") { [5, 6].lazy.to_enum(:each_with_index).to_a }
t("lazy each_slice") { x = (1..Float::INFINITY).lazy.each_slice(2); [x.class, x.compact.first(2), x.size] }
