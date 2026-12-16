def t
  r = yield
  p r
rescue Exception => e
  p [e.class, e.message]
end
t { (1..2**40).sum { |x| break x if x > 3; x } }
t { (1..2**40).sum(0.0) { |x| raise "boom" if x == 5; x } }
t { (1..3).sum { |x| x * 2 } }
t { (1...2000000).sum { |x| x % 3 } }
t { (1..2000000).sum(0.5) { |x| 1 } }
t { (1..2**40).sum(10) { |x| break x * 2 if x > 3; x } }
t { (1..10).sum }
t { (1..4).sum(100) }
t { ('a'..'c').sum('') }
t { (1.0..3.0).sum }
# Enumerator misc
t { e = [1, 2, 3].each; e.next; e.dup }
t { e = [1, 2, 3].each; e.next; e.next; e.next; (e.next rescue 0); e.dup.class }
t { [].each.dup.class }
t { f = [1, 2].each.freeze; [(f.next rescue $!.class), (f.rewind rescue $!.class), (f.feed(1) rescue $!.class), f.size] }
t { e = [1, 2, 3].lazy.map { _1 * 2 }; e.next; e.take(2) }
t { e = (1..).lazy.map { _1 * 2 }; e.next; e.first(2) }
t { [1, 2].each_slice(2).size }
t { [1, 2, 3].each.each_slice(2).size }
t { Enumerator.new { |y| y << 1 << 2 }.each_slice(2).size }
t { Enumerator.new { |y| y << 1 }.each_slice(2).size }
t { Enumerator.new { |y| y << 1 }.next.class }
t { e = Enumerator.new { |y| y << 1 }; e.next; (e.next rescue $!.result.class) }
t { e = Enumerator.new { |y| (y << 1).class }; e.next; (e.next rescue $!.result.class) }
t { 1.step(7, 3).dup }
t { 1.step(7, 3).clone }
t { Enumerator.product([1, 2], [3]).with_index.class }
t { Enumerator.product([1, 2], [3]).with_index { } }
t { Enumerator.product([1, 2], [3]).with_index.first(1) }
t { loop.size }
t { loop.class }
t { loop.first(2) }
t { n = 0; r = loop { n += 1; raise StopIteration, "x" if n > 2 }; [n, r] }
t { e = [1, 2].each; loop { e.next } }
t { Class.new.new.inspect.gsub(/0x\h+/, "0xX") }
t { e = Class.new { def each; yield 1; end }.new.to_enum; e.inspect.gsub(/0x\h+/, "0xX") }
t { Enumerator.new { |y| y << 1 }.each.inspect.sub(/0x\h+/, "0xX") }
t { e = [3, 4].each; e.next; e.rewind; e.feed(1); e.rewind; e.feed(2) }
t { e = [1, 2, 3].each_with_object([]); e.next; e.feed(:x); e.next; e.peek }
t { e = Enumerator.new { |y| r = y.yield(1); y << r }; e.next; e.feed(:fed); e.next }
t { e = [1, 2, 3].select; e.next; e.feed(true); e.next; e.feed(false); e.next; e.feed(true); (e.next rescue $!.result) }
t { e = [1, 2].each + [3]; e.feed(1) }
