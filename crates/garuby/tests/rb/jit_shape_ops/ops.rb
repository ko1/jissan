# (jit_shape_ops_0.rb to _3.rb: `$shard`, so that each ends in time under GC stress.)
# Every op and builtin that may run a method of the program between two uses of an object whose shape
# the JIT tested (docs/jit-opt.md 12): the method changes the object at the first or the second time it
# runs, and has run before without changing anything.  From the review of 2026-12-24
# (~/ruby/src/trials/2026-12-22-garuby-jit-teams/handoff/rev-shape/, whose dense.rb has all combinations).
# [name, statement(s), plain operand or nil].  h: the operand (an H, whose methods call fire!), o/p: other objects, i: Integer
SITES = [
  [:newhash, "{ h => 1 }; r << 1", "1"], [:newrange, "r << (h..h).class.to_s.size", "1"], [:defm, "def late = 1", nil], [:defd, "r << defined?(h.zork2).to_s", nil], [:catarr, "r << [1, *h, 2]", "[1, 2]"], [:dsym, 'r << :"x#{h}"', "1"], [:rest, "x, *y = h; r << x << y", "[1, 2]"], [:post, "*x, y = h; r << x << y", "[1, 2]"], [:cvarop, "r << (@@zz ||= fire!)", nil], [:gvar, "$zz = fire!; r << $zz", nil],
  [:direct, 'fire!', nil], [:interp, 'r << "s#{h}e"', '7'], [:interp2, 'r << "#{@a}#{h}#{@b}"', '7'], [:eq, 'r << (h == 1)', '1'], [:neq, 'r << (h != 1)', '1'],
  [:eql, 'r << h.eql?(1)', '1'], [:hkey, 'r << {h => 5}[h]', '1'], [:hset, '$hh[h] = i; r << $hh.size', '1'], [:hget, 'r << $hh[h].class', '1'],
  [:max, 'r << [h, h].max.class.to_s.size', nil], [:sort, 'r << [h, h].sort.size', nil], [:sortb, 'r << [2, 1].sort { |a, b| fire!; a <=> b }', nil], [:sortby, 'r << [2, 1].sort_by { |a| fire!; a }', nil],
  [:coerce, 'r << (1 + h)', '2'], [:coercef, 'r << (1.5 * h)', '2.0'], [:coercelt, 'r << (1 < h)', '2'], [:minus, 'r << (h - 1)', '3'], [:plus, 'r << (h + 1)', '3'], [:mul, 'r << (h * 2)', '3'], [:div, 'r << (h / 2)', '3'], [:mod, 'r << (h % 2)', '3'],
  [:lt, 'r << (h < 5)', '3'], [:ge, 'r << (h >= 5)', '3'], [:band, 'r << (h & 1)', '3'], [:bor, 'r << (h | 1)', '3'], [:shr, 'r << (h >> 1)', '3'],
  [:mm, 'r << h.zork(1)', nil], [:mmattr, 'h.zork = 1', nil], [:rtm, 'r << h.respond_to?(:zork2)', nil], [:toary, 'x, y = h; r << x << y', '[1, 2]'], [:toary_blk, '[h].each { |x, y| r << x << y }', '[1, 2]'], [:splat, 'r << [*h].size', '[1, 2]'], [:splatcall, 'r << va(*h)', '[1, 2]'],
  [:toproc, 'r << [1, 2].map(&h)', nil], [:tostr, 'r << ("a" + h)', '"b"'], [:arrplus, 'r << ([1] + h).size', '[1, 2]'], [:tohash, 'r << kw(**h)', '{k: 1}'], [:for, 'for x in h do r << x; end', '[1, 2]'], [:each, 'h.each { |x| r << x; @b = x }', '[1, 2]'], [:enum, 'r << h.map { |x| x + 1 }', '[1, 2]'], [:enumi, 'r << h.include?(9)', '[1, 2]'], [:inject, 'r << h.inject { |a, b| a + b }', '[1, 2]'],
  [:casew, 'case 1 when h then r << 1 else r << 2 end', '1'], [:casew2, 'case i when 1000, h, 5 then r << 1 else r << 2 end', '2'], [:casearr, 'case 1 when *[3, h] then r << 1 else r << 2 end', nil],
  [:aref, 'r << h[0]', '[1, 2]'], [:aset, 'h[0] = 1', '[1, 2]'], [:asetx, 'h[0] = @a; r << @b', '[1, 2]'], [:ltlt, 'h << 1', '[1, 2]'], [:opas, 'h[0] += 1', '[1, 2]'], [:orasgn, 'h[0] ||= 1', '[nil, 2]'], [:size, 'r << h.size', '[1, 2]'], [:length, 'r << h.length', '[1, 2]'], [:empty, 'r << h.empty?', '[1, 2]'], [:first, 'r << h.first', '[1, 2]'], [:last, 'r << h.last', '[1, 2]'],
  [:harr, 'r << @arr[0]', :arr], [:harrset, '@arr[0] = 5', :arr], [:harrpush, '@arr << 5', :arr], [:harrsize, 'r << @arr.size', :arr], [:hflo, 'r << (@f + 1.0)', :flo], [:hflt, 'r << (@f < 1.0)', :flo], [:hfmul, 'r << (@f * @f)', :flo], [:hfneg, 'r << -@f', :flo],
  [:hhash, 'r << @hs[:k]', :hs], [:hhset, '@hs[:k] = 3', :hs], [:defproc, 'r << $dp[$dk += 1]', nil],
  [:cmp, 'r << (h > 1)', '3'], [:clamp, 'r << h.between?(1, 2)', '3'], [:cmpeq, 'r << (h <=> 1)', '3'], [:cmis, 'r << H::Zork', nil], [:cmis2, 'r << H.const_get(:Zork3)', nil], [:inh, 'Class.new(H); r << 1', nil], [:madd, 'def h.foo = 1', nil], [:madd2, 'H.class_eval { def bar = 2 }', nil], [:incl, 'h.extend(HM)', nil], [:smadd, 'h.define_singleton_method(:q) { 1 }', nil],
  [:resc, 'begin; raise "x"; rescue RM; r << 1; end', nil], [:resc2, 'begin; Integer("z"); rescue TypeError, RM => e; r << e.class.to_s; end', nil], [:ens, 'begin; r << @a; ensure; fire!; end', nil], [:ens2, '[1].each { begin; break; ensure; fire!; end }', nil], [:ens3, 'begin; begin; raise "q"; ensure; fire!; end; rescue; r << @a; end', nil], [:retry, 'z = 0; begin; z += 1; fire!; raise "r" if z < 3; rescue; @b = z; retry; end', nil],
  [:defarg, 'r << da', nil], [:defarg2, 'r << dk', nil], [:not, 'r << !h', '1'], [:nilq, 'r << h.nil?', '1'], [:neg, 'r << -h', '1'], [:inv, 'r << ~h', '1'], [:callop, 'r << h.(1)', nil], [:match, 'r << (h =~ 1)', nil], [:succ, 'r << h.succ', '1'], [:tos, 'r << h.to_s', '1'], [:hashm, 'h.hash; r << 1', '1'], [:isa, 'r << h.is_a?(Integer)', '1'], [:zero, 'r << h.zero?', '1'],
  [:range, 'r << (1..5).step(2).to_a; fire!', nil], [:incq, 'r << [3, h].include?(4)', nil], [:idx, 'r << [3, h].index(4)', nil], [:flat, 'r << [[1], h].flatten.size', nil], [:insp, 'r << [h].inspect', nil], [:join, 'r << [1, h].join("-")', nil], [:catch, 'r << catch(:q) { fire!; throw :q, 4 }', nil],
  [:asgnr, '@a = fire!', nil], [:opasgn, '@a = (@a || 0) + fire!', nil], [:opasgn2, '@c += h if @c', '2'], [:oras, '@zz ||= fire!', nil], [:args, 'r << va(@a, fire!, @b)', nil], [:arrlit, 'r << [@a, fire!, @b]', nil], [:hashlit, 'r << {a: @a, f: fire!, b: @b}.values', nil], [:strlit, 'r << "#{@a}#{fire!}#{@b}"', nil], [:masgn, '@a, @b = @b, fire!', nil], [:masgn2, '@a, (@b, @c) = fire!, [@a, @b]', nil],
  [:sendm, 'send(:fire!)', nil], [:psend, 'public_send(:pfire)', nil], [:meth, 'method(:fire!).call', nil], [:symproc, '[self].each(&:pfire)', nil], [:sup, 'sup(1)', nil], [:pre, 'pre(1)', nil], [:definem, 'dm(1)', nil], [:procv, '$pr.call', nil], [:lam, '$la.(1)', nil], [:iexec, 'instance_exec(1) { |x| @b = x; fire! }', nil], [:ieval, 'o.instance_eval { fire!; @a = 9 }', nil], [:yld, 'yl { |x| fire!; r << @a << x }', nil], [:yld2, 'yl { |x| r << @a; @b = x; fire!; @a = x }', nil], [:blkarg, 'bl { fire! }', nil], [:yieldout, 'yield(self)', nil],
  [:brk, '[1, 2].each { |x| fire!; @a = x; break if x == 1 }', nil], [:nxt, '3.times { |x| next if x == 1; @b = x; fire!; r << @a }', nil], [:mapw, 'r << [1, 2].map { |x| fire!; (@a || 0) + x }', nil], [:ewi, '[1, 2].each_with_index { |x, y| @a = x; fire!; @b = y }', nil], [:upto, '1.upto(2) { |x| @a = x; fire!; r << @b }', nil], [:stepb, '1.step(3, 2) { |x| r << @a; fire!; @b = x }', nil], [:loopd, 'z = 0; loop { z += 1; fire!; r << @a; @b = z; break if z > 1 }', nil], [:extenum, 'e = [1, 2].each; r << e.next; fire!; r << e.next', nil], [:fib, 'f = Fiber.new { r << @a; fire!; Fiber.yield 1; @b = 3; fire!; 2 }; r << f.resume << @b << f.resume', nil], [:fibout, 'Fiber.yield(1); fire!', nil],
  [:attrw, 'h.at = 1', :plain], [:attrr, 'r << h.at', :plain], [:attrwo, 'h.at = @a; r << @b', :plain], [:opattr, 'h.at += 1', :plain],
  [:subarr, 'r << $sa[0]', nil], [:subarrs, '$sa[0] = 1', nil], [:subpush, '$sa << 1', nil], [:subsize, 'r << $sa.size', nil], [:subhash, 'r << $sh[:a]', nil], [:subhset, '$sh[:a] = 1', nil], [:substr, 'r << "#{$ss}"', nil], [:substrp, 'r << ($ss + "a").size', nil],
  [:cobj, 'r << O2.new(2).a', nil], [:newfire, 'NF.new; r << 1', nil], [:dupc, 'NC.dup; r << 1', nil], [:cvar, 'self.class.cfire', nil], [:definedq, 'r << defined?(@zz) << (fire!; defined?(@b)).to_s', nil], [:ivdef, 'r << instance_variable_defined?(:@b); fire!; r << instance_variable_defined?(:@b)', nil], [:gcs, 'fire!; GC.start', nil], [:swapo, 'o, p = p, o; fire!', nil], [:selfo, 'o = self; fire!; o.a = 3', nil], [:blkset, '[1].each { o = p; fire! }', nil], [:rebind, 'q = o; o = self; q.b = 5; fire!; r << o.a << q.a', nil],
]
MUTS = {
  rma: "t.rm(:@a)", freeze: "t.freeze", add20: "t.add(20)", rmaddb: "t.rm(:@a); t.instance_eval { @n1 = 5; @a = 88 }",
  swapo: "t.freeze; u.rm(:@a)", extend: "t.extend(EX)", singleset: "def t.a=(x); @b = x; end",
}
PRELUDE = <<'RUBY'
$n = 0; $at = -1; $act = [proc { |t, u| 1 }, nil]; $t = $u = nil; $hh = {1 => 2}; $dk = 0; $j = nil
def fire!
  $n += 1
  $act[$n == $at ? 1 : 0].call($t, $u)
  1
end
module EX
  def a = 33
  def get_b = 34
  def set_a(x) = 35
end
module HM
  def self.extended(x) = fire!
end
class H
  include Comparable
  include Enumerable
  def self.const_missing(n) = (fire!; 12)
  def self.inherited(k) = (fire!; super)
  def self.method_added(n) = ((fire!) if $go)
  def singleton_method_added(n) = fire!
  def to_s = (fire!; "H")
  def inspect = (fire!; "I")
  def ==(x) = (fire!; x.equal?(self))
  def !=(x) = (fire!; true)
  def eql?(x) = (fire!; true)
  def hash = (fire!; 5)
  def <=>(x) = (fire!; 1)
  def coerce(x) = (fire!; [x, 2])
  %w[- + * / % & | >> [] =~ call zorp].each { |m| define_method(m) { |x| fire!; 4 } if m != "[]" }
  def -(x) = (fire!; 4)
  def +(x) = (fire!; 5)
  def *(x) = (fire!; 6)
  def [](x) = (fire!; 7)
  def []=(x, y)
    fire!
  end
  def <<(x) = (fire!; self)
  def method_missing(n, *a) = n.to_s.start_with?("zork") ? (fire!; 13) : super
  def respond_to_missing?(n, p = false) = (fire! if n == :zork2; n == :zork2)
  def to_ary = (fire!; [1, 2])
  def to_a = (fire!; [1, 2])
  def to_str = (fire!; "str")
  def to_hash = (fire!; {k: 1})
  def to_proc = (fire!; proc { |x| fire!; x })
  def each
    yield 1
    fire!
    yield 2
  end
  def ===(x) = (fire!; true)
  def size = (fire!; 2)
  def length = (fire!; 2)
  def empty? = (fire!; false)
  def first = (fire!; 1)
  def last = (fire!; 1)
  def ! = (fire!; false)
  def nil? = (fire!; false)
  def zero? = (fire!; false)
  def -@ = (fire!; -4)
  def ~ = (fire!; -5)
  def succ = (fire!; 9)
  def is_a?(x) = (fire!; false)
  def at = (fire!; 4)
  def at=(x)
    fire!
  end
end
class Plain
  attr_accessor :at
  def initialize = @at = 3
end
module RM
  def self.===(x) = (fire!; true)
end
class SA < Array
  def [](i) = (fire!; super)
  def []=(i, x)
    fire!
    super
  end
  def <<(x) = (fire!; self)
  def size = (fire!; super)
end
class SH < Hash
  def [](i) = (fire!; super)
  def []=(i, x)
    fire!
    super
  end
end
class SS < String
  def to_s = (fire!; self)
  def +(x) = (fire!; super)
end
$sa = SA.new([1, 2]); $sh = SH.new; $ss = SS.new("ss")
$dp = Hash.new { |h, k| fire!; k & 1 }
$pr = proc { fire! }
$la = ->(x) { fire! }
class O2
  attr_accessor :a, :b
  def initialize(k)
    @a = k; fire!; @b = @a
  end
end
class NF
  def self.new = (fire!; super)
  def initialize = fire!
end
class NCC
  def initialize_copy(x)
    fire!
    super
  end
end
NC = NCC.new
class Par
  def sup(x) = (fire!; x)
  def pre(x) = x
  def self.cfire = fire!
end
module Prep
  def pre(x) = (fire!; super)
end
RUBY
HELPERS = <<'RUBY'
  attr_accessor :a, :b, :c, :nx
  attr_writer :arr, :f, :hs
  def get_a = @a
  def get_b = @b
  def set_a(x)
    @a = x
  end
  def set_b(x)
    @b = x
  end
  def pair(x) = [x.a, x.b]
  def self.method_added(n) = ((fire!) if $go && n == :late)
  def three(x)
    @a = x; @b = x + 1
    fire!
    @c = x + 2
    @a
  end
  def add(n) = n.times { |k| instance_variable_set(:"@n#{k + 1}", 100 + k) }
  def rm(v) = instance_variable_defined?(v) ? remove_instance_variable(v) : nil
  def pfire = fire!
  def sup(x) = (@b = x; super; @a)
  prepend Prep
  define_method(:dm) { |x| @b = x; fire!; @a }
  def yl
    yield 1
    @c = 6
    yield 2
  end
  def bl(&b) = (@b = 1; b.call; @a)
  def va(*a) = a.size
  def kw(k: 0) = k
  def da(x = @a, y = fire!, z = @b) = z
  def dk(x: fire!, y: @b) = y
  def inspect = "#<#{self.class}>"
  def st
    instance_variables.map { |v| "#{v[1..]}=#{sh1(instance_variable_get(v))}" }.join(",") + (frozen? ? "!" : "")
  end
RUBY
SHOW = <<'RUBY'
def sh1(x)
  case x
  when Integer, Float, String, Symbol, nil, true, false then x.inspect
  when Array then x.class == Array ? "[" + x.map { |y| sh1(y) }.join(",") + "]" : "SA"
  when Hash then "Hash"
  else x.class.to_s
  end
end
RUBY
FORMS = [
  ->(s) { ["r << @a << @b << @c", s, "r << @a << @b << @c << @a"] },
  ->(s) { ["@a = i; @b = i + 1; @c = i + 2", s, "@c = i + 3; @b = i + 4; @a = i + 5"] },
  ->(s) { ["k = 0", "while k < 3", "r << @b", s, "@c = k", "r << @b << @a", "k += 1", "end", "r << @c"] },
  ->(s) { ["[1, 2].each do |q|", "r << @b", s, "@c = q", "r << @b", "end", "r << @c"] },
  ->(s) { ["r << @b << pair(o)", "begin", s, "@c = 1", "rescue ZeroDivisionError", "return 0", "end", "r << @a << @b << pair(o)"] },
  ->(s) { ["r << get_b << o.b", s, "set_b(i); o.b = 4", "r << get_b << @c << o.get_a"] },
]
eval(PRELUDE)
eval(SHOW)
$go = true
# (differences from CRuby that are not the JIT's: docs/todo.md; `fibout` needs a Fiber around it)
skip = %i[newhash newrange defd hkey hget hset arrplus fibout]
u = 0
SITES.reject { |s| skip.include?(s[0]) }.each_with_index do |(name, site, plain), n|
  next if n % 4 != $shard
  # each site with two of the changes and two of the forms
  [[MUTS.keys[n % MUTS.size], n % FORMS.size], [MUTS.keys[(n + 1) % MUTS.size], (n / 5 + 2 * n + 1) % FORMS.size]].each do |mut, fm|
    c = "C#{u += 1}"
    hp = plain == :plain ? "Plain.new" : (plain.is_a?(String) ? plain : "H.new")
    bait = { arr: "x.arr = h", flo: "x.f = h", hs: "x.hs = h" }[plain]
    eval <<~RUBY
      class #{c} < Par
        #{HELPERS}
        def initialize(k)
          @a = k; @b = k + 1; @c = k + 2
          @arr = [1, 2]; @f = 0.5; @hs = {k: 2}
        end
        def go(i, o, p, h)
          r = $r = []
          #{FORMS[fm][site].join("\n")}
          r
        end
      end
      $act[1] = proc { |t, u| #{MUTS[mut]} }
      def turn(i, at)
        x = #{c}.new(i); y = #{c}.new(5); z = #{c}.new(8)
        h = at < 0 && i % 4 != 3 ? #{hp} : H.new
        #{bait && "#{bait} if at > 0 || i % 4 == 3"}
        $n = 0; $at = at; $t = #{%i[extend singleset].include?(mut) || fm == 4 && u.odd? ? "y" : "x"}; $u = z
        res = begin
          x.go(i, y, z, h) { |v| fire! }
        rescue StandardError => e
          [e.class.to_s, $r]
        end
        $at = -1
        "\#{sh1(res)} n=\#{$n} | \#{x.st} | \#{y.st}"
      end
    RUBY
    34.times { |i| turn(i, -1) }
    puts "#{name} #{mut} #{fm} #{turn(4, -1)}"
    [1, 2].each { |at| puts "  at #{at}: #{turn(3, at)}" }
  end
end
