# frozen_string_literal: true

module JitFuzz
  # `refine_mix`: a few classes and modules, refinements of them (and of Integer, String, Array), functions
  # written before, between and after the `using`s (which may not run, or run in a loop), code of other files
  # (an `eval` of its own, with and without a `using`), and changes of the plain and the refined methods
  # while the functions are hot (docs/refinements.md).  The loops that count are outside of every refinement.
  class RefineMix
    def self.generate(seed) = new(seed).generate

    def initialize(seed)
      @seed = seed
      @r = Random.new(seed ^ 0x2545F491)
      @out = []
      @u = 0
    end

    MS = %w[m0 m1 m2 m3].freeze
    def pk(*a) = a[@r.rand(a.size)]
    def pct(n) = @r.rand(100) < n
    def emit(*s) = @out.concat(s)
    def uid = @u += 1

    # the body of a method `m` with the parameter `x`; lv: it may call only the methods after `m`
    def body(m, ref)
      i = MS.index(m) || 9
      more = MS[(i + 1)..] || []
      v = pk('x', '1', "#{uid}", ':s', '@v')
      a = ["[:#{ref}#{uid}, #{v}]", "(@v ? [@v, x] : #{v})"]
      a << "[#{pk(*more)}(#{v}), #{uid}]" << "[self.#{pk(*more)}(x), x]" << "[1, 2].map { |y| #{pk(*more)}(y) }" unless more.empty?
      if ref != :K || pct(40)
        a.push("[:#{ref}#{uid}, super]", "[super(#{v}), #{uid}]", "(super rescue #{uid})", "[1].each { |y| return [y, super(y)] }", "[(defined?(super) ? 1 : 2), x]") * 2
        a.concat(a.last(5))
      end
      pk(*a)
    end

    def meth(m, ref) = pk("def #{m}(x) = #{body(m, ref)}", "def #{m}(x) = #{body(m, ref)}", "#{pk('private ', '', '', 'protected ')}def #{m}(x) = #{body(m, ref)}")

    def op(ref)
      pk("def +(o) = [:plus#{uid}, #{ref == :K ? 'o' : "(super rescue 0)"}]", "def [](i) = [:at#{uid}, i]", "def ==(o) = #{pk('true', 'false', ':eq')}", "def to_s = \"s#{uid}\"",
         "def ===(o) = #{pk('true', 'false')}", "def ! = :not#{uid}", "def size = #{uid}", "def -@ = :neg#{uid}", "def []=(i, v)\n$set = [i, v, #{uid}]\nend")
    end

    def core(k)
      case k
      when 'Integer' then pk("def +(o) = super(o).itself", "def +(o) = super(#{pk('1', 'o')})", "def *(o) = #{uid}", "def m0(x) = [self, x, :int]", "def to_s = \"i\" + super", 'def zero? = :z', 'def <(o) = !super', "def ===(o) = #{pk('true', 'super')}", 'def -(o) = o')
      when 'String' then pk('def size = 99', 'def +(o) = super(o) + "!"', "def m1(x) = [size, x]", 'def ==(o) = :seq', 'def %(o) = :fmt')
      when 'Array' then pk('def size = super + 100', 'def [](i) = [:ar, super]', 'def <<(x) = super(x).push(:r)', "def m0(x) = [size, x]", 'def first = :f', 'def map = (block_given? ? super : :nomap)')
      end
    end

    # the refinements of one module
    def refines(name)
      n = @r.rand(1..3)
      lines = ["module #{name}"]
      n.times do
        k = pk('K0', 'K1', 'K2', 'K0', 'K1', 'X0', 'X1', 'Integer', 'String', 'Array')
        ds = Array.new(@r.rand(1..4)) { %w[Integer String Array].include?(k) ? core(k) : (pct(65) || k.start_with?('X') ? meth(pk(*MS), :R) : op(:R)) }
        ds << "def z#{uid % 3}(x = 0) = [:z, x, m0(x)]" if pct(30)
        ds << "alias #{pk(*MS)} #{pk(*MS)}" if pct(8) && k.start_with?('K')
        ds << 'import_methods Imp' if pct(12) && !%w[Integer String Array].include?(k)
        lines << "refine(#{k}) do" << ds << 'end'
      end
      (lines << 'end').flatten.join("\n")
    end

    def expr(d = 0)
      o = pk('o', 'o', 'o', 'q')
      m = pk(*MS)
      x = pk('i', '1', '2.5', 'nil', 'q', ':a')
      e = [
        "#{o}.#{m}(#{x})", "#{o}.#{m}(#{x})", "#{o}.#{m}(#{x})", "#{o}&.#{m}(#{x})", "#{o}.send(:#{m}, #{x})", "#{o}.public_send(:#{m}, #{x})", "#{o}.__send__(\"#{m}\", #{x})", "#{o}.method(:#{m}).call(#{x})",
        "#{o}.respond_to?(:#{m})", "defined?(#{o}.#{m})", "#{o} + #{x}", "#{o}[#{x}]", "(#{o}[1] = #{x}; $set)", "#{o} == #{x}", "#{o} != q", "\"<\#{#{o}}>\"", "!#{o}", "-#{o}", "#{o}.size",
        "[#{o}].map(&:z#{@r.rand(3)})", "(case i when #{o} then :hit when 3 then :three else :no end)", "i + #{pk('1', 'i', '2.5')}", 'i * 3', '"#{i}"', '(i < 5)', '[i, 2].size', '[i, 2][1]', '"ab".size', '"a" + "b"',
        "i.m0(1)", '[3].m0(i)', "\"xy\".m1(i)", "#{o}.z#{@r.rand(3)}(i)", '[[1, 2].map { |y| y + 1 }, i]', "#{o}.instance_eval { #{m}(i) }", "[1, 2].inject(:+)", '(i.zero? ? 1 : 2)', "#{o}.class.instance_method(:#{m}).bind(#{o}).call(i)",
        "#{o}.dup.#{m}(#{x})", "Module.used_modules.size", "(a = i; a += 1; a)", "(i - 1)", "#{o}.singleton_methods.size", "#{o}.#{m}",
      ]
      e.reject! { |x| x.match?(/send|method\(|method\)|respond_to/) } if @thin
      d < 2 && pct(25) ? "[#{expr(d + 1)}, #{expr(d + 1)}]" : pk(*e)
    end

    def func(name)
      emit "def #{name}(o, q, i)"
      n = @r.rand(1..3)
      n.times { |k| emit "r#{k} = #{pct(35) ? "(#{expr} rescue $!.class)" : expr}" }
      emit "r0 = [r0, [i, 2].map { |y| #{expr} }]" if pct(20)
      emit "$lg << (#{expr} rescue 0).class" if pct(15)
      emit "[#{Array.new(n) { |k| "r#{k}" }.join(', ')}]", 'end'
      @fs << name
    end

    def use
      m = "R#{@r.rand(@nr)}"
      emit pk("using #{m}", "using #{m}", "using #{m}", "using #{m} if #{pk('$never', 'true')}", "2.times { |k| using #{m} if k == 1 }", "send(:using, #{m})", "[1].each { using #{m} }")
    end

    def change
      return "module R0; refine(#{pk('K0', 'K1')}) { #{meth(pk(*MS), :R)} }; end" if @thin
      k = pk('K0', 'K1', 'K2', 'X0', 'X1')
      m = pk(*MS)
      r = "R#{@r.rand(@nr)}"
      pk("class_reopen(#{k}) { #{meth(m, :K).delete_prefix('private ').delete_prefix('protected ').sub(' = ', "\n").gsub('super rescue', 'x rescue').gsub(/super\((.*?)\)/, '\1').gsub('super', 'x')}\nend }",
         "module #{r}; refine(#{pk('K0', 'K1', 'X0')}) { #{meth(m, :R)} }; end", "module #{r}; refine(#{pk('K0', 'K1')}) { #{op(:R)} }; end", "module #{r}; refine(Integer) { #{core('Integer')} }; end",
         "#{pk('K0', 'K1', 'K2')}.include(X#{@r.rand(2)})", "#{pk('K0', 'K1')}.prepend(Module.new { def #{m}(x) = [:pre, super] })", "#{k}.send(:private, :#{m})", "#{k}.send(:public, :#{m})", "#{k}.send(:remove_method, :#{m})",
         "def (OS[0]).#{m}(x) = [:own, x]", "#{k}.send(:undef_method, :#{m})", "class Integer; def m0(x) = :plain; end", "module #{r}; refine(#{pk('K0', 'K1')}) { undef_method :#{m} }; end", 'GC.start')
    end

    def generate
      @fs = []
      @nr = @r.rand(1..4)
      emit "# jitfuzz seed=#{@seed} family=refine_mix", '$lg = []; $set = nil; $never = false; $VERBOSE = nil'
      emit 'def class_reopen(k, &b) = k.class_eval(&b)'
      emit 'def sh(v) = case v when Array then "[" + v.map { |x| sh(x) }.join(",") + "]" when K0, K2 then "#<" + v.class.name.to_s + ">" when Method, Proc then "m" else v.inspect end'
      # (all four: CRuby loses the method of a superclass when an included module without it has it refined,
      # docs/refinements.md 6)
      %w[X0 X1].each { |x| emit "module #{x}", *MS.shuffle(random: @r).map { |m| meth(m, :K) }, 'end' }
      emit 'module Imp', "def m1(x) = [:imp, m2(x), \"\#{self.class}\"]", "def z2(x = 0) = [1, x].map { |y| m3(y) }", 'end'
      emit 'class K0', 'attr_accessor :v', 'def initialize(v) = @v = v', *MS.map { |m| "def #{m}(x) = #{pk("[:k0, x]", "[:k0#{uid}, @v]", 'x')}" }, *Array.new(@r.rand(0..2)) { op(:K) }, 'end'
      # A class refined for a method it only inherits: CRuby's `send`, `method`, `respond_to?` and `private` are
      # wrong about it outside of the refinement too (docs/refinements.md 6), so `thin` programs do not ask.
      @thin = pct(30)
      own = @thin ? MS.sample(@r.rand(0..3), random: @r) : MS.shuffle(random: @r)
      emit 'class K1 < K0', *("include X#{@r.rand(2)}" if pct(60)), *("prepend X#{@r.rand(2)}" if pct(30)), *own.map { |m| meth(m, :K) }, 'end'
      emit 'class K2', 'attr_accessor :v', 'def initialize(v) = @v = v', *("include X#{@r.rand(2)}" if pct(50)), *MS.shuffle(random: @r).map { |m| "def #{m}(x) = [:k2, x]" }, 'end'
      emit 'OS = [K0.new(1), K1.new(2), K2.new(3), K1.new(nil)]'
      emit "FS = []", 'def drive(n, from = 0)', 'i = from', 'while i < from + n', 'j = 0', 'while j < FS.size', 'f = FS[j]',
           'o = OS[(i % 7 == 6 ? i + j : j) % 4]; q = OS[i % 3]',
           'r = begin; send(f, o, q, i); rescue NoMethodError, TypeError, ArgumentError, NameError, SystemStackError => e; [e.class, e.message[0, 40]]; end',
           'puts "#{i} #{f} #{sh(r)}" if i % 9 == 0 || i > from + n - 3 || i < from + 2', 'j += 1', 'end', '$ch&.call(i)', 'i += 1', 'end', 'end'
      @nr.times { |k| emit refines("R#{k}") }
      func('f0')
      fl = -> { emit "FS.replace(%i[#{@fs.join(' ')}])" }
      if pct(40)
        fl.()
        emit "drive(#{pk(5, 35)})"
      end
      @r.rand(1..3).times do |k|
        use
        func("f#{@fs.size}") if pct(80)
        if pct(35)
          emit 'eval(<<\'FILE\', nil, "other.rb", 1)'
          use if pct(60)
          func("f#{@fs.size}")
          emit 'FILE'
        end
        if pct(25)
          emit "class K#{@r.rand(3)}"
          use_in = "using R#{@r.rand(@nr)}"
          emit use_in if pct(50)
          emit "def in#{k}(q, i) = [#{expr.gsub(/\bo\b/, 'self')}, (#{expr.gsub(/\bo\b/, 'q')} rescue 0)]", 'end'
          emit "def f#{@fs.size}(o, q, i) = o.in#{k}(q, i)"
          @fs << "f#{@fs.size}"
        end
      end
      func("f#{@fs.size}")
      cs = Array.new(@r.rand(0..3)) { [pk(1, 3, 28, 30, 31, 33, 40), change] }.uniq(&:first)
      emit '$ch = proc do |i|', 'case i'
      cs.each { |t, c| emit "when #{t} then begin; #{c.start_with?('module', 'class ') ? "eval(<<'CH')\n#{c}\nCH\n" : c}\nrescue NameError, TypeError, ArgumentError => e; puts e.class; end" }
      emit 'when 1000 then 0', 'end', 'end'
      fl.()
      emit "drive(#{pk(36, 50, 80)})"
      if pct(30)
        emit '$ch = nil'
        use
        func("f#{@fs.size}")
        fl.()
        emit "drive(#{pk(6, 40)}, 100)"
      end
      emit 'puts $lg.tally.inspect'
      "#{@out.join("\n")}\n"
    end
  end
end
