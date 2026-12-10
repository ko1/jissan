def t; r = yield; p r; rescue Exception => e; puts "#{e.class}: #{e.message}"; end
t { [1, nil].min }
t { [nil, 1].max }
t { [3, nil, 1].minmax }
t { [3, 1, 2].min }
t { [3, 1, 2].max }
t { [3, 1, 2].minmax }
t { [].min }
t { [].minmax }
t { [3, 1, 2].min { |a, b| b <=> a } }
t { [3, 1, 2].max { |a, b| b <=> a } }
t { [3, 1, 2].min(2) }
t { [3, 1, 2].max(2) { |a, b| a <=> b } }
t { [1, 2].min { nil } }
t { %w[b a c].min }
t { [1.5, 1].max }
t { nil.to_a }
t { nil.to_f }
t { Kernel.String(3) }
t { Kernel.Integer("3") }
t { Kernel.Array(nil) }
t { {a: 1}.eql?({a: 1}) }
t { {a: 1}.eql?({a: 1.0}) }
t { {a: 1}.eql?({a: 2}) }
t { {a: 1, b: 2}.hash == {b: 2, a: 1}.hash }
t { {a: 1}.hash == {a: 2}.hash }
t { {a: 1}.hash.class }
t { {{a: 1} => 2}[{a: 1}] }
t { {[{b: 1}] => 3}[[{b: 1}]] }
t { {a: 1}.eql?([[:a, 1]]) }
o = Object.new
t { [o, 1].max }
t { [o, 1].min }
t { [1, o].max }
t { [1, o].min }
t { [nil, 1].max }
t { [nil, 1].min }
t { [1, nil].max }
t { [1, nil].min }
t { [:a, 1].max }
t { [1, :a].min }
t { [o, 1, 2].max }
