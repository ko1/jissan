# Kernel#throw is a non-local exit: no rescue sees it, ensure runs, $! does not change; per fiber.
def t(n)
  r = begin; yield; rescue Exception => e; "#{e.class}: #{e.message}"; end
  puts "#{n}: #{r.inspect} #{$!.inspect}"
end
t(1) { catch(:x) { begin; throw :x, 1; rescue Exception; end; 2 } }
t(2) { catch(:x) { begin; throw :x, 1; ensure; puts "ens #{$!.inspect}"; end; 2 } }
t(3) { catch(:a) { catch(:b) { throw :a, 3 }; 4 } }
t(4) { catch(:a) { catch(:a) { throw :a, 3 }; 4 } }
t(5) { catch(:a) { catch(:b) { throw :b, 3 } + 4 } }
t(6) { throw :zz }
begin; throw :zz, 9; rescue UncaughtThrowError => e; p e.tag, e.value, e.message, e.to_s, e.backtrace.map { _1.sub(/.*?:/, "") }, e.class.superclass; end
t(7) { catch { |tag| throw tag, 7 } }
t(8) { catch(:x) { |*a| a } }
t(9) { catch(:x) { throw :x } }
t(10) { s = "s"; catch(s) { throw "s", 1 } }
t(11) { s = "s"; catch(s) { throw s, 1 } }
t(12) { catch(1) { throw 1, 2 } }
t(13) { catch(:x) { Fiber.new { throw :x, 1 }.resume; 2 } }
t(14) { catch(:x) { Fiber.new { catch(:x) { throw :x, 1 } + 5 }.resume + 2 } }
def y1 = (begin; yield; ensure; puts "y1 #{$!.inspect}"; end)
def y2 = [1, 2].each { |x| y1 { yield x } }
t(15) { catch(:x) { y2 { |x| throw :x, x if x == 2 }; 0 } }
t(16) { begin; raise "a"; rescue; catch(:x) { begin; raise "b"; rescue; throw :x, $!.message; end }; [$!.message]; end }
t(17) { catch(:x) { begin; throw :x, 1; ensure; begin; raise "in"; rescue => e; p e.cause; end; end } }
t(18) { catch(:x) { begin; throw :x, 1; ensure; throw :x, 2; end } }
t(19) { catch(:x) { begin; throw :x, 1; ensure; raise "over"; end } }
t(20) { catch }
t(21) { catch(:a) }
t(22) { throw }
t(23) { throw 1, 2, 3 }
t(24) { catch(1, 2) { } }
t(25) { Kernel.catch(:a) { Kernel.throw :a, 5 } }
t(26) { catch(:x) { [3, 1, 2].sort { |a, b| throw :x, :sorted } } }
t(27) { catch(:x) { { a: 1 }.each { |k, v| throw :x, [k, v] } } }
t(28) { catch(:x) { define_singleton_method(:foo) { throw :x, :bm }; foo } }
t(29) { l = -> { throw :x, :lam }; catch(:x) { l.call; 1 } }
t(30) { catch(:x) { catch(:y) { throw :x, 1 } rescue 5 } }
t(31) { catch(:x) { (throw :x, 1) rescue 5 } }
def m32 = catch(:x) { return 32 }
t(32) { m32 }
t(33) { catch(:x) { break 33 } }
t(34) { catch(:x) { next 34 } }
t(35) { (1..3).map { |i| catch(:x) { throw :x, i * 2 } } }
def rec(n) = n == 0 ? (throw :deep, :ok) : rec(n - 1)
t(36) { catch(:deep) { rec(3000) } }
t(37) { catch(:deep) { rec(3000) } }
t(38) { catch(:x) { begin; begin; throw :x, 1; ensure; puts "a"; end; ensure; puts "b"; end } }
t(39) { catch(:x) { e = [1, 2].each; Enumerator.new { |y| y << 1; throw :x, 1 }.next; 2 } }
t(40) { catch(:x) { Enumerator.new { |y| throw :x, 1 }.next; 2 } }
def m41(x = throw(:x, 41)) = x
t(41) { catch(:x) { m41 } }
t(42) { catch(:x, &proc { |t| throw t, 42 }) }
t(43) { catch(:x, &:to_s) }
t(44) { method(:catch).call(:q) { throw :q, 44 } }
t(45) { i = 0; r = catch(:done) { loop { i += 1; throw :done, i if i > 50 } }; r }
t(46) { catch(nil) { throw nil, 1 } }
def m47; yield; ensure; return 47; end
t(47) { catch(:x) { m47 { throw :x, 1 } } }
t(48) { catch(:x) { [1].each { |a| begin; throw :x, 1; ensure; next; end }; 48 } }
t(49) { catch(:x) { begin; throw :x, 1; rescue (puts "evaluated"; StandardError); end } }
class AnyE; def self.===(o) = (puts "asked"; true); end
t(50) { catch(:x) { begin; throw :x, 1; rescue AnyE; end; 2 } }
t(51) { [1].each { y1 { break 51 } } }
def m52 = [1].each { begin; y1 { return 52 }; rescue AnyE; end }
t(52) { m52 }
t(53) { catch(Object.new) { throw Object, 1 }.sub(/0x\h+/, "") }
p (begin; throw :"a b"; rescue ArgumentError => e; e.message; end)
t(54) { UncaughtThrowError.new(:a, 1, "m").message }
t(56) { UncaughtThrowError.new }
p [:catch, :throw].map { Kernel.private_instance_methods.include?(_1) }
begin; throw :zz; rescue UncaughtThrowError => e; p e.backtrace[0][/in .*/], (e.cause); end
begin; raise "x"; rescue; begin; throw :zz; rescue UncaughtThrowError => e; p e.cause; end; end
