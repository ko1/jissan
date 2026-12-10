# Lazy#to_enum / enum_for return a Lazy; Enumerable#minmax's pairwise order; Comparable#clamp's argument checks.
def t = (yield rescue [$!.class, $!.message])
l = (1..5).lazy
%i[take_while map select zip take with_index each_slice foo].each { |m| p l.to_enum(m) }
p l.to_enum, l.enum_for(:take_while) { 3 }, l.to_enum(:each_slice, 2)
p l.to_enum(:take_while).size, l.enum_for(:map) { 7 }.size
p l.to_enum(:take_while).each { |x| x < 3 }
e = (1..6).lazy
p t { e.to_enum(:map).each { _1 * 2 }.first(3) }, t { e.to_enum(:select).each(&:even?).first(2) }
p t { e.to_enum(:take_while).each { _1 < 4 }.to_a }, t { (1..3).lazy.to_enum(:each_slice, 2).to_a }
p t { (1..Float::INFINITY).lazy.to_enum(:map).first(2) }
p t { l.to_enum(1) }
p l.eager.class

p t { [1, nil].each.minmax }, t { [nil, 1].each.minmax }, t { [1, "a"].each.minmax }
p t { [3, 1, 2].each.minmax { |a, b| b <=> a } }, t { (1..4).each_entry.minmax }, t { [5].each.minmax }, t { [].each.minmax }
p t { {a: 1, b: 2}.minmax }, t { [2, 2, 1, 3, 3].each.minmax }, t { [1, 2].each.minmax { nil } }

p t { 5.clamp(1) }, t { 5.clamp("a") }, t { 5.clamp(nil) }, t { 5.clamp(1...3) }, t { 5.clamp(...3) }
p t { 5.clamp(1..) }, t { 5.clamp(..3) }, t { 5.clamp(1...) }, t { 5.clamp(nil...3) }, t { 5.clamp(1, 3) }
p t { 5.clamp(3, 1) }, t { 5.clamp(1, 2, 3) }, t { 5.0.clamp(1...3) }, t { "b".clamp("a".."c") }
