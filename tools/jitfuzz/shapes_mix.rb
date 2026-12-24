# frozen_string_literal: false

module JitFuzz
  # `shapes_mix`: methods that mix uses of instance variables with ops that may call the program's
  # own methods, on a few objects of one class, and what changes a shape at some of the calls (docs/
  # jit-opt.md 12).  From a review of that pass (gen4.rb of handoff/rev-shape, 2026-12-24); another mix
  # than focus.rb's `shapes`: `begin` / `ensure`, `yield` of values, lambdas, destructuring, `case`.
  class ShapesMix
    def self.generate(seed) = new(seed).generate

    def initialize(seed)
      (@seed, @r, @u, @text) = seed, Random.new(seed), 0, []
    end

    def puts(*lines) = @text.concat(lines)

def pk(*a) = a[@r.rand(a.size)]
def iv = "@#{pk('a','b','c','d')}"
def rd = iv
def st(d, vs, ind)
  v = pk(*vs); @u += 1; u = @u
  s = case @r.rand(d > 2 ? 17 : 27)
  when 0,1 then "#{v} += #{rd}"
  when 2 then "#{iv} = #{v}"
  when 3 then "#{iv} = #{rd} + 1"
  when 4 then "#{v} += ar[#{pk(0,1,-1,7)}]"
  when 5 then "ar << #{v}"
  when 6 then "ar[#{pk(0,1)}] = #{rd}"
  when 7 then "#{v} += ar.size"
  when 8 then "#{v} += o.#{pk('a','b')}"
  when 9 then "o.#{pk('a','b','n')} = #{v}"
  when 10 then "fl = fl + 1.5; #{v} += 1 if fl > 3.0"
  when 11 then "#{v} += #{pk('sg','so(o)','sw(ar)','sset(3)','o.sg',"o.sset(#{v})",'sy { |q| @a = q; @b }','o.sy { |q| @c = @a; q }','sadd')}"
  when 12 then "p#{u}, q#{u} = *ar; #{v} += p#{u} + #{rd}"
  when 13 then "#{v} += (case #{v} when KK then #{rd} when ar then 1 else #{rd} end)"
  when 14 then "s#{u} = \"a\#{#{v}}\"; #{iv} = s#{u}.size"
  when 15 then "$hk.call(self, o) if $hk && #{v}.#{pk('odd?','even?')}"
  when 16 then "l#{u} = -> { #{iv} = #{rd} + 2 }; #{pk("l#{u}.call", "ar.rotate!(1)", "ar[0, 1] = ar")}; #{v} += #{rd}"
  when 17,18 then "if #{pk("#{v}.even?", iv, '$hk', 'fl > 9.0')}\n#{bl(d,vs,ind)}else\n#{bl(d,vs,ind)}end"
  when 19,20 then "i#{u} = 0\nwhile i#{u} < #{pk(2,3,5)}\n#{bl(d,vs,ind)}i#{u} += 1\n#{pk('','',"next if i#{u} == 1\n","break if #{v} > 5000\n")}end"
  when 21 then "#{pk(2,3)}.times { |k#{u}|\n#{bl(d,vs+["k#{u}"],ind)}}"
  when 22 then "[1, #{rd}].#{pk('each','map')} { |k#{u}|\n#{bl(d,vs,ind)}#{v} += k#{u} }"
  when 23 then "begin\n#{bl(d,vs,ind)}rescue FrozenError, TypeError, NoMethodError\n#{v} += 7 + #{rd}\nensure\nfl += 0.5\nend"
  when 24 then "sy { |k#{u}| #{v} += k#{u}\n#{bl(d,vs,ind)}#{pk('',"next 1 if #{v}.odd?\n","break if #{v} > 3000\n")}#{v} }"
  when 25 then "o.sy { |k#{u}| #{v} += #{rd}\n#{bl(d,vs,ind)}#{rd} }"
  else "#{v} += (o.equal?(self) ? #{rd} : o.mm(ar))"
  end
  s + "\n"
end
def bl(d, vs, ind) = Array.new(@r.rand(1..3)) { st(d + 1, vs, ind) }.join

    def generate
puts "# jitfuzz seed=#{@seed} family=shapes_mix"
ms = @r.rand(1..3)
puts "KK = 3", "$hk = nil", "class C", "attr_accessor :a, :b, :n", <<R
def initialize(k); @t = nil; @d = 1 if k == 1; @a = k; @b = 2; @c = 3; @d = 5 if k != 1; end
attr_writer :t
def trig = ($hk.call(self, self) if $hk)
def sg = @a
def so(o) = o.a + @b
def sw(ar) = (x = @a; ar[0] + @a + x)
def sset(x)
  @a = x
  @b = @a
  trig if @t
  @b + @a
end
def sadd
  y = @a
  if @t
    @late = 1
    trig
  end
  @b = y
  @a + @c
end
def sy; x = @a; y = yield(1); z = @a; y2 = yield(x); @b = z; y + y2 + @a; end
def mm(ar) = (@c = ar.size; @c + @a)
def show = instance_variables.map { |v| "\#{v}=\#{instance_variable_get(v)}" }.join(",")
R
ms.times { |m| puts "def go#{m}(o, ar, x, fl)\ny = 1\n", Array.new(@r.rand(4..11)) { st(0, %w[x y], 0) }.join, "[x, y, fl, ar.is_a?(Array) ? ar.size : 0]\nend" }
puts "end"
ch = ['s.remove_instance_variable(:@a); s.a = 6', 's.remove_instance_variable(:@c); s.n = 8', 'o.remove_instance_variable(:@a); o.a = 9', 's.freeze', 'o.freeze',
 '$n2 = ($n2 || 0) + 1; 12.times { |i| s.instance_variable_set(:"@w#{i}", i) }', '12.times { |i| o.instance_variable_set(:"@w#{i}", i) }',
 'x = s.b; s.remove_instance_variable(:@b); s.remove_instance_variable(:@c); s.instance_variable_set(:@c, x); s.b = 12', 'def s.a = 55', 'def o.b=(x); @b = 1; @zz = 2; end',
 's.instance_variables.reverse_each { |v| x = s.remove_instance_variable(v); s.instance_variable_set(v, x) }', 'GC.start']
puts "class BA; def initialize(s, o) = (@s, @o = s, o)", "def z = $hk&.call(@s, @o)", "def [](i) = (z; 2)", "def []=(i, v); z; end", "def <<(x) = (z; self)", "def size = (z; 4)", "def ===(x) = (z; x.odd?)", "def to_a = (z; [3, 4])", "def rotate!(n) = (z; self)", "end"
puts "class C; def self.const_missing(n) = 4; end"
puts "H = [#{Array.new(3) { "proc { |s, o| #{pk(*ch)} }" }.join(", ")}]"
per = @r.rand(4..14)
puts <<R
os = nil
#{@r.rand(60..160)}.times do |i|
  $n = i
  os = [C.new(0), C.new(i % #{pk(2, 3, 50)}), C.new(0)] if i % #{pk(1, 1, 5)} == 0
  s = os[0]; s.t = (i % 3 == 0 && !s.frozen? ? true : nil) unless s.frozen?; o = os[#{pk('0', '1', 'i % 2', 'i % 3')}]
  hot = i % #{per} == #{per - 1}
  $hk = hot ? H[i / #{per} % 3] : nil
  ar = hot && i % 4 != 0 ? BA.new(s, o) : [1, 2, 3]
  #{ms}.times do |m|
    r = begin s.send(:"go\#{m}", o, ar, i % 6, 0.5).inspect rescue $!.class.to_s end
    puts "\#{i} \#{m} \#{r} \#{s.show} | \#{o.show}"
  end
end
R

@text.map(&:chomp).join("\n") + "\n"
    end
  end
end
