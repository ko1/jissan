class TI; def to_int; 2; end; end
class T5; def to_int; 5; end; end
def t; yield; rescue => e; "#{e.class}: #{e.message}"; end
a = [1, 2, 3, 4]
p a.at(TI.new), a[TI.new], a[TI.new, TI.new], a.fetch(TI.new), a.first(TI.new), a.last(TI.new)
p a.dup.insert(TI.new, :y), a.rotate(TI.new), a.dup.rotate!(TI.new), a.dup.slice!(TI.new), a.dup.slice!(TI.new, TI.new)
p a.dup.delete_at(TI.new), a.flatten(TI.new), 2.5.then { |f| a.at(f) }
p a.fetch(10) { |i| "block:#{i}" }
p t { a.at(nil) }
p t { a.at("x") }
p t { a.fetch(10) }
p t { [1, 2].insert(-5, :z) }
p t { [1, 2].insert(-3, :z) }
p "hello"[TI.new], "hello"[TI.new, TI.new], "hi".rjust(T5.new, "*"), "hello".to_i(TI.new)
p t { "x"[nil] }
