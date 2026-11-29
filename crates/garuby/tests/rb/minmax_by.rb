def t; p yield; rescue Exception => e; p [e.class, e.message]; end
t { [3, 1, 2].minmax_by { |x| -x } }
t { [].minmax_by { |x| -x } }
t { [7].minmax_by { |x| -x } }
t { [1, 2, 3, 4, 5].minmax_by { |x| 0 } }
t { [[1, :a], [1, :b], [1, :c]].minmax_by { |x| x[0] } }
t { [[1, :a], [1, :b], [1, :c], [1, :d]].minmax_by { |x| x[0] } }
t { [[2, :a], [1, :b], [2, :c], [1, :d], [2, :e]].minmax_by { |x| x[0] } }
t { [[1, :a], [2, :b], [1, :c], [2, :d], [1, :e]].minmax_by { |x| x[0] } }
t { %w[b aa c dd e].minmax_by(&:size) }
t { [3, "a"].minmax_by { |x| x } }
t { [3, nil].minmax_by { |x| x } }
t { ["a", 3.5].minmax_by { |x| x } }
t { ["a", :b].minmax_by { |x| x } }
t { [1, 2, 3].minmax_by { |x| x == 3 ? "a" : 1 } }
t { [1, 2, 3].minmax_by { |x| x == 2 ? "a" : 1 } }
t { (1..5).minmax_by { |x| x % 3 } }
t { { a: 1, b: 0 }.minmax_by { |k, v| v } }
t { [1, 2].minmax_by.class }
t { [1, 2].minmax_by.size }
class E; include Enumerable; def each; yield 3; yield 1; yield 2; end; end
t { E.new.minmax_by { |x| x } }
t { E.new.minmax_by.class }
