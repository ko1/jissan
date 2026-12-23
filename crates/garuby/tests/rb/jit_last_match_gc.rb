# what the review of sem-1 found
def ga = 3.times { 2000.times { "g" * 20 }; GC.start }
def mkf(i) = Fiber.new { x = "in#{i}"; Fiber.yield 1; x }.tap(&:resume)
def mk(i) = ("ab" =~ /b/; $~.instance_variable_set(:@f, mkf(i)); proc { $~ })
a = 20.times.map { |i| mk(i) }; ga; b = 20.times.map { |i| mkf(100 + i) }; ga
p a.map { |x| x.call.instance_variable_get(:@f).resume }, b.map(&:resume)
def mk2(s) = (s =~ /./; proc { $~ })
a = Array.new(3000) { mk2("k") }; GC.start; p a.map { |x| x.call[0] }.tally
def lb = ("m" =~ /m/; -> {})
l = lb; p l.binding.eval("$~"); l.binding.eval('"leak" =~ /leak/'); p lb.binding.eval("$~"), l.binding.eval("$~")
def rl = (l = -> {}; l.binding.eval("return 5"); 6)
p rl
p (lb.binding.eval("return 5") rescue $!.class)
"S" =~ /S/; %w[a b].lazy.grep(/b/).to_a; p $~
"S" =~ /S/; p %w[a b].lazy.grep(/b/) { $~ }.to_a, $~
"S" =~ /S/; p %w[a b c].slice_before(/b/).to_a, $~
"S" =~ /S/; p %w[a b c].slice_after(/b/).to_a, $~
f = Fiber.new { begin; raise "inf"; rescue; Fiber.yield; end }; f.resume; begin; f.raise("fr"); rescue => e; p e.cause; end
f = Fiber.new { Fiber.yield }; f.resume; begin; raise "o"; rescue; begin; f.raise("fr"); rescue => e; p e.cause; end; end
f = Fiber.new { begin; Fiber.yield; rescue => e; p e.cause; 1 / 0; end }; f.resume; begin; f.raise("fr"); rescue => e; p e.cause; end
begin; raise "o"; rescue; begin; case 1; in 2; end; rescue NoMatchingPatternError => e; p e.cause; end; end
begin; raise "o"; rescue; begin; 1 => 2; rescue NoMatchingPatternError => e; p e.cause; end; end
begin; raise "o"; rescue; begin; { a: 1 } => { b: }; rescue NoMatchingPatternKeyError => e; p e.cause; end; end
z = RuntimeError.new("fz").freeze
begin; raise "o"; rescue; begin; raise z; rescue => e; p e.class, e.cause; end; end
def rd = $~
def rd1 = $1
def m1(s) = s =~ /(.)/
def nx(s) = s[/z/]
def small(a, b) = a + b
def go(i)
  s = i.to_s
  s =~ /(\d)$/
  x = rd; y = rd1; nx("z"); m1("qq"); small(i, 1)
  raise "bad #{i}" unless x.nil? && y.nil? && $1.to_i == i % 10
  i = 0
  while i < 3
    "w#{i}" =~ /w(.)/; m1("u"); i = small(i, 1)
    raise "loop" unless $1.to_i == i - 1
  end
  $~[0]
end
p (1..300).map { |i| go(i) }.tally
def thr(x) = throw(:t, x)
def co(i) = catch(:t) { small(i, 1); thr(i); 5 }
p (1..300).sum { |i| co(i) }
def dv(a, b) = a / b
def ca(i) = (begin; raise "c#{i}"; rescue; dv(i, i % 2); end)
p (1..200).map { |i| ca(i) rescue [$!.class, $!.cause.message == "c#{i}"] }.tally.select { |k, _| Array === k }
