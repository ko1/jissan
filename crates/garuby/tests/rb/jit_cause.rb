# Exception#cause of the errors the interpreter raises, and the cause: of raise.
def c(n)
  yield
  puts "#{n}: none"
rescue Exception => e
  a = []
  while e && a.size < 6
    a << "#{e.class}(#{e.message.lines.first&.chomp})"
    e = e.cause
  end
  puts "#{n}: #{a.join(' <- ')} #{$!.class}"
end
def r(m = "a") = (begin; raise m; rescue; yield; end)
c(1) { r { 1 / 0 } }
c(2) { r { nil.foo } }
c(3) { r { Integer("z") } }
c(4) { r { [1].first("x") } }
c(5) { r { "a" + 1 } }
c(6) { r { UndefinedConst } }
c(7) { r { undefined_local } }
c(8) { r { "a".freeze << "b" } }
c(9) { r { def z(a); end; z } }
c(10) { r { r("b") { 1 / 0 } } }
c(11) { r { [3, 1].sort { nil } } }
c(12) { r { raise "x", cause: nil } }
c(13) { r { raise "x", cause: RuntimeError.new("given") } }
c(14) { r { raise } }
c(15) { r { raise $! } }
c(16) { (raise "m" rescue 1 / 0) }
c(17) { begin; raise "a"; ensure; begin; 1 / 0; rescue => e; p e.cause; end; end }
c(18) { begin; raise "a"; ensure; 1 / 0; end }
c(19) { begin; 1 / 0; rescue => z; begin; raise "q"; rescue; raise z; end; end }
c(20) { z = (1 / 0 rescue $!); r { raise z } }
c(21) { z = RuntimeError.new("fresh"); r { raise z } }
c(22) { r { [1].each { |x| x.foo } } }
c(23) { r { loop { raise StopIteration } } }
c(24) { r { [1].each.tap { |e| e.next; e.next } } }
c(25) { r { {}.fetch(:a) } }
c(26) { r { begin; eval("1 +"); rescue SyntaxError => e; p e.cause; end } }
c(27) { r { eval("1/0") } }
c(28) { r { Fiber.new { 1 / 0 }.resume } }
c(29) { r { f = Fiber.new { Fiber.yield; 1 / 0 }; f.resume; f.resume } }
c(30) { r { Float("x") } }
c(31) { r { [1, 2].fetch(9) } }
c(32) { r { def rr(n) = rr(n + 1); rr(0) } }
c(34) { r { :a <=> 1; Comparable.instance_method(:clamp).bind(1).call(2, 1) } }
c(35) { r { begin; 1 / 0; rescue; end; nil.bar } }
c(36) { r { require "nonexistent_zz" } }
c(37) { r { catch(:a) { throw :b } } }
c(39) { def mk = proc { return 1 }; r { mk.call } }
c(40) { a = RuntimeError.new("a"); b = RuntimeError.new("b"); begin; raise a, cause: b; rescue; begin; raise b, cause: a; rescue => e; raise e; end; end }
c(41) { a = (raise "a" rescue $!); begin; raise a, cause: a; end }
c(42) { x = begin; raise "1"; rescue; begin; raise "2"; rescue; $!; end; end; raise x }
c(43) { r { Struct.new(:a).new(1, 2) } }
c(44) { r { a, b = nil; a.b = 1 } }
c(47) { r { raise 1 } }
c(48) { r { raise "a", "b", "c", "d" } }
c(49) { r { exit } }
def viam = 1 / 0
c(51) { r { viam } }
c(52) { r { [2, 0].map { |x| 1 / x } } }
c(53) { begin; raise "p"; rescue => e; end; 1 / 0 }
c(54) { (0 / 0 rescue 1 / 0) }
c(55) { begin; begin; raise "in"; ensure; Integer("w") rescue p($!.cause); end; rescue => e; raise TypeError; end }
e = (r { 1 / 0 } rescue $!); p e.dup.cause, e.exception.cause, e.exception("n").cause, e.clone.cause
p e.instance_variables, e.full_message(highlight: false).lines.size
puts e.full_message(highlight: false).gsub(__FILE__, "F")
300.times { |i| r { nil.zork } rescue ($!.cause.message == "a" or p i) }
 def show(e) = (a = []; while e && a.size < 5; a << "#{e.class}(#{e.message})"; e = e.cause; end; puts a.join(" <- "))
 begin
   a = RuntimeError.new("a")
   begin
     raise a
   rescue
     begin
       raise "b"
     rescue
       raise a
     end
   end
 rescue Exception => e
   show e
 end
 begin
   begin; raise "x"; rescue; a = RuntimeError.new("a"); begin; raise "b", cause: a; rescue; raise a; end; end
 rescue Exception => e
   show e
 end
 begin; a = RuntimeError.new("a"); raise a, cause: a; rescue => e; show e; end
 begin; raise "x", cause: 1; rescue => e; show e; end
 begin; raise a, cause: RuntimeError.new("n"); rescue => e; show e; end
 begin; raise a, cause: nil; rescue => e; show e; end
 begin; raise a; rescue => e; show e; begin; raise "w"; rescue; begin; raise e; rescue => f; show f; end; end; end
 b = RuntimeError.new("b")
 begin; begin; raise a, cause: b; rescue; raise b, cause: a; end; rescue => e; show e; end
a = RuntimeError.new("a")
begin; raise a, cause: RuntimeError.new("n"); rescue => e; p e.cause; end
b = RuntimeError.new("b")
begin; raise b; rescue; end
begin; raise b, cause: RuntimeError.new("n"); rescue => e; p e.cause; end
x = ->(e){ p e.cause }
begin; raise "x", cause: 1; rescue => e; p e.cause; end
begin; raise b, cause: RuntimeError.new("m"); rescue => e; p e.cause; end
begin; raise b, cause: nil; rescue => e; p e.cause; end
begin; raise RuntimeError, cause: nil; rescue => e; p e.cause; end
begin; raise "q"; rescue; begin; raise b, cause: nil; rescue => e; p e.cause; end; end
begin; raise "q"; rescue; begin; z = RuntimeError.new("z"); raise z, cause: nil; rescue => e; p e.cause; begin; raise z; rescue; p $!.cause; end; end; end
