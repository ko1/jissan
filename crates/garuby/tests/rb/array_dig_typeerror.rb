def t; yield; rescue Exception => e; puts "#{e.class}: #{e.message}"; end
t { p [1, [2]].dig(0, 1) }
t { p [[1]].dig(0, 0, 0) }
t { p({a: 1}.dig(:a, :b)) }
t { p({a: {b: [1]}}.dig(:a, :b, 0)) }
t { p [nil].dig(0, 1) }
t { p [Object.new].dig(0, 1) }
d = Object.new; def d.dig(*a) = [:dug, a]
t { p [d].dig(0, 1, 2) }
m = Object.new; def m.method_missing(n, *a) = [n, a]
t { p [m].dig(0, 5) }
t { p [1].dig }
t { p nil.to_i }
