def t; yield; rescue Exception => e; puts "#{e.class}: #{e.message}"; end
class TA; def to_ary; [:x, 9]; end; end
class BA; def to_ary; 1; end; end
class NA; def to_ary; nil; end; end
t { p [1,2].to_h }
t { p [[1,2,3]].to_h }
t { p [[1]].to_h }
t { p [TA.new].to_h }
t { p [BA.new].to_h }
t { p [NA.new].to_h }
t { p [[1,2]].to_h { |a, b| [b, a] } }
t { p [1].to_h { |a| a } }
t { p [1].to_h { |a| [a] } }
t { p [1].to_h { |a| TA.new } }
t { p [1].to_h { |a| BA.new } }
t { p({a: 1}.to_h { |k, v| [v, k] }) }
t { p({a: 1}.to_h { |k, v| k }) }
t { p({a: 1}.to_h { |k, v| [k] }) }
t { p({a: 1}.to_h { |k, v| [k, v, 1] }) }
t { p({a: 1}.to_h { |k, v| TA.new }) }
t { p({a: 1}.to_h { |k, v| BA.new }) }
t { p({a: 1}.to_h { |k, v| NA.new }) }
t { p({a: 1}.to_h { |k| k }) }
t { p({a: 1}.to_h { |*k| [k, 1] }) }
class H < Hash; end
h = H.new; h[1] = 2
t { p h.to_h.class }
t { p h.to_h { |k, v| [k, v] }.class }
t { p({a: 1}.to_h(1)) }
t { p (1..3).to_h { |x| [x, x] } }
t { p({a: 1}.each_entry.to_h) }
t { p({a: 1}.to_h { break 5 }) }
t { x = {a: 1, b: 2}; p x.to_h { |k, v| x.delete(:b); [k, v] } }
t { p [[1, 2]].each.to_h }
