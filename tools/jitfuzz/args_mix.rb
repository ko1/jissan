# frozen_string_literal: true

module JitFuzz
  # `args_mix`: hot functions that pass arguments on in every way (`*a` of a `ruby2_keywords` method, `*a, **k`,
  # `...`, `send`, a Proc, `define_method`, `super`, `method_missing`), constants that an `autoload` puts nearer
  # while they are read, hooks (`const_added`, `append_features`, `extend_object`, `included`) that come and go,
  # and subclasses of Module (docs/ruby2_keywords.md, docs/autoload.md).  `require` of the autoloads is the
  # program's own: it evaluates a String of the program.
  class ArgsMix
    def self.generate(seed) = new(seed).generate

    def initialize(seed)
      @seed = seed
      @r = Random.new(seed ^ 0x1F123BB5)
      @u = 0
    end

    def pk(*a) = a[@r.rand(a.size)]
    def pct(n) = @r.rand(100) < n
    def uid = @u += 1

    # who takes the arguments
    TAKERS = ['def t%d(*a) = [:p, a]', 'def t%d(a = :no, h: 0) = [a, h]', 'def t%d(*a, h: 0) = [a, h]', 'def t%d(*a, **k) = [a, k]', 'def t%d(a) = [:one, a]', 'def t%d(a, b = 7) = [a, b]', 'def t%d(*a, z) = [a, z]', 'def t%d(a = 1, *r, k: 2, **o, &b) = [a, r, k, o, b&.call]',
              'def t%d(*a, **nil) = a', 'def t%d(...) = t0(...)', 'def t%d(a, b) = [b, a]', 'def t%d = :none', 'def t%d(**k) = k', 'def t%d(*a, h:) = [a, h]', 'define_method(:t%d) { |*a, **k| [:dm, a, k] }', 'define_method(:t%d) { |a = 3, h: 4| [:dm, a, h] }'].freeze

    def args
      pk('', 'i', 'i, 2', '1, h: i', 'h: i', 'i, h: 2', '{ h: i }', '1, { h: i }', '*e', '1, *e', '*[i]', '*[i, { h: 1 }]', '**{}', 'i, **{}', '**kh', 'i, **kh', '*[1], h: i', '"s" => i', 'i, k: 1, h: 2', '*lk', 'i, *lk', '*lk, 1', '*lk, h: 3', 'lk[-1]', 'lk[-1], *e', '*lk, **{}', '[i, 1]')
    end

    def pass(m)
      t = "t#{@r.rand(@n)}"
      a = pk('*a', '*a', '*a', '*a', '*a.dup', '*a[0..]', '0, *a', '*a, 9', '*a, z: 1', '*a, **{}', 'a.last', '*a.map(&:itself)', 'a.last, *[]')
      c = a.start_with?('a.last') ? 0 : @r.rand(8)
      case c
      when 1 then "send(:#{t}, #{a})"
      when 2 then "__send__(*[:#{t}, *a])"
      when 3 then "method(:#{t}).call(#{a})"
      when 4 then "public_send(:#{t}, #{a})"
      when 5 then "->(*x, **y) { #{t}(*x, **y) }.call(#{a})"
      when 6 then "[1].map { #{t}(#{a}) }"
      else "#{t}(#{a})"
      end
    end

    def fwd(k)
      b = pct(75) ? pass(k) : "(begin; #{pass(k)}; rescue ArgumentError => x; [:ae, x.message]; end)"
      case @r.rand(10)
      when 0 then "def f#{k}(*a, **o) = t#{@r.rand(@n)}(*a, **o)"
      when 1 then "def f#{k}(...) = t#{@r.rand(@n)}(...)"
      when 2 then "def f#{k}(*a) = #{b}"
      when 3 then "ruby2_keywords define_method(:f#{k}) { |*a| #{b} }"
      when 4 then "ruby2_keywords def f#{k}(*a) = yield(*a)"
      when 5 then "ruby2_keywords def f#{k}(x = 5, *a) = [x, #{b}]"
      else "ruby2_keywords def f#{k}(*a#{pk('', '', ', &b')}) = #{b}"
      end
    end

    def fcall(k, o = pk('o', 'o', 'q'))
      b = pk('', '', '', ' { |*z| z }', ' { |z, h: 6| [z, h] }', ' { |*z, **y| [z, y] }', ' { |z| z }')
      pk("#{o}.f#{k}(#{args})#{b}", "#{o}.f#{k}(#{args})#{b}", "#{o}.f#{k}(#{args})#{b}", "#{o}.send(:f#{k}, #{args})#{b}", "#{o}.gone#{k}(#{args})", "#{o}.keep(#{args})", "#{o}.t#{@r.rand(@n)}(#{args})", "PR.call(#{args})", "NEW.new(#{args}).v")
    end

    CONSTS = %w[AA BB CC DD].freeze
    def const_file(c)
      v = "[:#{c.downcase}#{uid}]"
      pk("module Ns; #{c} = #{v}; end", "module Ns; #{c} = #{v}; end", "Ns::#{c} = #{v}", "module Ns; class #{c}; def self.to_s = 'n#{uid}'; end; end", "$hk << :nothing", "module Ns; #{c} = #{v}; #{c}.push(#{c}.size); end", "raise 'file' if ($n#{c} = $n#{c}.to_i + 1) < 2; module Ns; #{c} = 1; end", "module Ns; #{CONSTS[(CONSTS.index(c) + 1) % 4]} rescue 0; #{c} = 5; end")
    end

    def change(j)
      c = pk(*CONSTS)
      pk("SRC['#{c}#{j}'] = #{const_file(c).inspect}; Ns.autoload(:#{c}, '#{c}#{j}')", "SRC['#{c}#{j}'] = #{const_file(c).inspect}; Ns.autoload(:#{c}, '#{c}#{j}')", "SRC['#{c}#{j}'] = #{const_file(c).inspect}; Ns.send(:remove_const, :#{c}) if Ns.const_defined?(:#{c}, false); Ns.autoload(:#{c}, '#{c}#{j}')",
         "Ns.send(:remove_const, :#{c}) if Ns.const_defined?(:#{c}, false)", "Ns.const_set(:#{c}, #{uid}) unless Ns.const_defined?(:#{c}, false)", "#{c} = #{uid}",
         "class A; #{fwd(@r.rand(5))}; end", "class A; #{format(pk(*TAKERS), @r.rand(@n))}; end", "class B; ruby2_keywords def f#{@r.rand(5)}(*a) = [:b, super]; end", "class A; ruby2_keywords :f#{@r.rand(5)}; end",
         "o.extend(Mg.new(#{uid}))", "B.include(Mg.new(#{uid}))", "A.prepend(Mg.new(#{uid}))", "class Module; def const_added(n) = ($hk << n unless n == :INT_STRESS; nil); private :const_added; end", "class Mg; def append_features(b) = ($hk << :af; #{pk('super', 'super', 'nil')}); end",
         "class Mg; def extend_object(b) = ($hk << :eo; #{pk('super', 'super', 'nil')}); end", "class Mg; def included(b) = $hk << [:inc, b]; end", "class A; def self.method_removed(n) = $hk << [:r, n]; remove_method(:f#{@r.rand(5)}) rescue 0; #{fwd(4)}; end", 'GC.start')
    end

    def reads
      c = pk(*CONSTS)
      pk("Ns.g#{c}", "Ns.g#{c}", "Ns.g#{c}", "Ns::#{c}", "Ns.const_get(:#{c})", "Ns.h#{c}", "Ns.autoload?(:#{c})", "Ns.const_defined?(:#{c})", "defined?(Ns::#{c})")
    end

    def generate
      @n = @r.rand(4..7)
      o = ["# jitfuzz seed=#{@seed} family=args_mix", '$VERBOSE = nil; $hk = []; SRC = {}']
      o << "module Kernel\nalias __rq require\ndef require(n) = SRC.key?(n) ? (eval(SRC[n], TOPLEVEL_BINDING); true) : __rq(n)\nend"
      o << CONSTS.map { |c| "#{c} = :top_#{c.downcase}" }
      o << "module Ns" << CONSTS.map { |c| "def self.g#{c} = #{c}\ndef self.h#{c} = defined?(#{c}) ? [1].map { #{c} } : :undef" } << 'end'
      o << "class Mg < Module\ndef initialize(n) = (@n = n; define_method(:keep) { |*a, **k| [:mg, n, super(*a, **k)] })\ndef tag = @n\nend"
      o << 'class A' << 'def t0(*a, **k) = [:t0, a, k]' << (1...@n).map { |k| format(pk(*TAKERS), k) } << 5.times.map { |k| fwd(k) }
      o << 'ruby2_keywords def keep(*a) = a' << "ruby2_keywords def method_missing(n, *a) = n.to_s.start_with?('gone') ? #{pass(9)} : super" << "def respond_to_missing?(n, p = false) = n.to_s.start_with?('gone')" << 'end'
      o << 'class B < A' << pk("ruby2_keywords def f#{@r.rand(5)}(*a) = [:sup, super]", "ruby2_keywords def f#{@r.rand(5)}(*a) = super(*a)", "def f#{@r.rand(5)}(*a, **k) = super", "def f#{@r.rand(5)}(...) = super") << 'end'
      o << 'PR = proc { |*a| AO.t0(*a) }.ruby2_keywords' << 'AO = A.new'
      o << "class NEW; attr_reader :v; def initialize(#{pk('*a, **k', 'a = 1, h: 2', '*a')}) = @v = #{'[' + pk('binding.local_variables.size', 'self.class') + ']'}; end"
      o << 'def show(x) = x.inspect.gsub(/0x\h+/, "0x")'
      o << "def try\nyield\nrescue ArgumentError, NameError, TypeError, RuntimeError => x\n[x.class, x.message.lines.first.to_s.gsub(/0x\\h+/, '0x')[0, 90]]\nend"
      # `send(*z)` hot with plain arguments, then with a marked Hash (which goes on as a copy)
      o << "def sy(q, z) = q.#{pk('send', '__send__')}(*z)" << "def syl(q, n)\nm = q.keep(h: 1)[-1]\nn.times { |j| q.sy(q, [:one, j]) }\nx = sy(q, [:one, m])\n[x.equal?(m), Hash === x && Hash.ruby2_keywords_hash?(x), sy(q, [:one, { h: 1 }]), (sy(q, [:one, Hash.ruby2_keywords_hash({})]) rescue $!.class)]\nend" << 'class A; def one(a) = a; def sy(q, z) = q.send(*z); end'
      ks = @r.rand(2..4).times.map do |k|
        es = Array.new(@r.rand(1..3)) { pct(30) ? reads : pct(12) ? "(i == 45 ? syl(#{pk('o', 'q')}, 70) : i)" : fcall(@r.rand(5)) }
        o << "def w#{k}(o, q, i)\ne = []\nkh = { h: i }\nlk = o.keep(i, h: i)\n[#{es.join(', ')}]\nend"
        k
      end
      o << 'o = A.new; q = B.new' << 'last = {}'
      o << 'i = 0' << "while i < #{pk(60, 80, 100)}"
      at = [1, 5, 29, 30, 31, 33, 40, 41, 45, 50].sample(@r.rand(2..5), random: @r)
      o << 'case i' << at.sort.each_with_index.map { |t, j| "when #{t} then try { #{change(j)} }.then { |r| r = r.class unless r.is_a?(Array); puts \"-- #{t} \#{show(r) if r == NilClass}\" }" } << 'end'
      ks.each { |k| o << "r = show(try { w#{k}(o, q, #{pk('i', 'i', '1')}) }); (puts \"#{k} \#{i} \#{r}\"; last[#{k}] = r) if i < 3 || i % 10 == 9 || last[#{k}] && last[#{k}].size != r.size" }
      o << 'i += 1' << 'end'
      o << 'puts show($hk.map { |x| x.is_a?(Module) ? 0 : x })' << 'puts show([Ns.constants.sort, A.ancestors.size, B.ancestors.size])'
      "#{o.flatten.join("\n")}\n"
    end
  end
end
