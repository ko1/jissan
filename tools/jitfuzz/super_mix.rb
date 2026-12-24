# frozen_string_literal: true

module JitFuzz
  # `super_mix`: class trees with `super` in many shapes (blocks, lambdas called later, `define_method`,
  # another occurrence of the module, other arguments), called in many ways, and changed in between; every
  # other program with refinements of the classes.  From the review of the refinements (gen_super.rb of
  # handoff/rev-ref, 2026-12-24), without its aliases: `super` in an alias of a mixed in module's method goes
  # on from the module's first occurrence here (docs/refinements.md 6); nor an `include` into a module that a
  # class and its superclass both have (docs/todo.md: the ancestors differ from CRuby's).
  class SuperMix
    def self.generate(seed) = new(seed).generate

    MS = %w[a b c].freeze

    def initialize(seed)
      @seed = seed
      @ref = (seed / 25).odd?
      @r = Random.new(seed * 7919)
      @u = 0
    end

    def pk(*a) = a[@r.rand(a.size)]
    def pct(n) = @r.rand(100) < n
    def uid = @u += 1
    def sup
      pk('super', 'super', 'super()', 'super(x + 1)', '[1].map { super(x + 1) }', '[1].each { |q| return [:ret, super(q)] }', '-> { super(x + 2) }.call', 'proc { super(x + 2) }.call', '[1].map { |q| [q].map { |z| super(x + z) } }',
         'super(x, *y)', 'super(*[x, 5])', 'super(x) { 3 }', 'super(x, &nil)', '(defined?(super) ? super(x) : :nosup)', '(super rescue $!.class)', 'begin; raise "q"; rescue; super(x); end', '[1].inject(0) { |s, q| super(q) }', '(l = -> { super(x + 3) }; [1].map { l.call })')
    end
    def body(m)
      i = uid
      pk("[:n#{i}, #{sup}]", "[:n#{i}, #{sup}]", "[:n#{i}, #{sup}, #{sup}]", "[:n#{i}, x, (yield if block_given?)]", "[:n#{i}, x]", "[:n#{i}, #{pk(*(MS - [m]))}(x + 1), #{sup}]", "[:n#{i}, ((y[0].call if Proc === y[0])), #{sup}]", "[:n#{i}, super(x, -> { [:l#{i}, super(x + 1)] })]")
    end
    def bodyd(m) = body(m).gsub(/\bsuper\b(?![(])/, 'super(x)').gsub('defined?(super(x))', 'defined?(super)').gsub('(yield if block_given?)', ':yb')
    def meth(m, kinds = %i[def def def dm dml])
      g = '($d += 1) > 60 && raise("deep")'
      case pk(*kinds)
      when :def then "def #{m}(x = 0, *y, &bk); #{g}; #{body(m)}; ensure; $d -= 1; end"
      when :dm then "define_method(:#{m}) { |x = 0, *y, &bk| #{g}; begin; #{bodyd(m).gsub('return [:ret, super(q)]', '[:nret, super(q)]')}; ensure; $d -= 1; end }"
      when :dml then "define_method(:#{m}, &->(x = 0, *y, &bk) { #{g}; begin; #{bodyd(m).gsub('return [:ret, super(q)]', '[:nret, super(q)]')}; ensure; $d -= 1; end })"
      end
    end
    # (what is mixed in again while it runs)
    def late(k)
      ["def q = -> { [:q#{k}, super().call] }", "def rr = ((yield if block_given?); [:r#{k}, super() { }])", "def fq = Fiber.new { Fiber.yield; f = super(); f.resume; [:f#{k}, f.resume] }"]
    end
    def use(tag)
      l = []
      3.times { |k|
        MS.each { |m|
          e = @ref ? pk("OS[#{k}].#{m}(1)", "OS[#{k}].#{m}(1) { 9 }", "[1, 2].map { |z| OS[#{k}].#{m}(z) }", "OS[#{k}].then { |z| z.#{m} }", "Fiber.new { OS[#{k}].#{m}(1) }.resume") : pk("OS[#{k}].#{m}(1)", "OS[#{k}].#{m}(1)", "OS[#{k}].#{m}(1) { 9 }", "OS[#{k}].send(:#{m}, 1)", "OS[#{k}].public_send(:#{m})", "OS[#{k}].method(:#{m}).call(1)", "OS[#{k}].method(:#{m}).unbind.bind(OS[#{k}]).call(1)", "[OS[#{k}]].map { |z| z.#{m}(3) }", "OS[#{k}].instance_eval { #{m}(1) }", "OS[#{k}].respond_to?(:#{m})", "Fiber.new { OS[#{k}].#{m}(1) }.resume")
          l << "t('#{tag}#{k}#{m}') { #{e} }"
        }
      }
      l << "t('#{tag}nw') { [OS[2].nw0, (OS[1].nw1 rescue 0)] }" if @ref
      l
    end

    def generate
      o = []
      o << "# jitfuzz seed=#{@seed} family=super_mix refine=#{@ref}" << '$VERBOSE = nil; $d = 0'
      o << "def sh(v) = case v when Array then '[' + v.map { |q| sh(q) }.join(',') + ']' when Proc then 'pr' else v.inspect end"
      o << 'def t(n) = ($d = 0; puts "#{n} #{begin; sh(yield); rescue SystemStackError; "SSE"; rescue NoMethodError, NameError, ArgumentError, TypeError, RuntimeError => e; "#{e.class}: #{e.message[/\\A.*?(?= for |\\z)/m][0, 90]}"; end}")'
      4.times { |k| o << "module M#{k}"; o << "include M#{@r.rand(k)}" if k > 0 && pct(30); o << "prepend M#{@r.rand(k)}" if k > 0 && !@ref && pct(15); MS.each { |m| o << meth(m) if @ref || pct(55) }; o << late(k); o << "end" }
      o << 'class C0' << MS.map { |m| meth(m, %i[def]).sub(/; \$d.*/m, '').then { "def #{m}(x = 0, *y, &bk) = [:base#{uid}, x, y.size]" } } << "def q = -> { :q0 }" << 'def rr = :r0' << 'def fq = Fiber.new { Fiber.yield; :f0 }' << 'end'
      (1..3).each do |k|
        o << "class C#{k} < C#{k - 1}"
        pk(0, 1, 1, 2).times { o << "#{pk('include', 'include', 'prepend')} M#{@r.rand(4)}" }
        MS.each { |m| o << meth(m) if pct(45) }
        o << late("c#{k}") if pct(35)
        if pct(20) then o << 'def method_missing(n, *a) = n.to_s =~ /^[abc]$/ ? [:mm, n, a.size] : super' end
        o << "undef #{pk(*MS)}" if pct(6)

        o << 'end'
      end
      if @ref
        o << 'module R0; end; module R1; include R0; end'
        @r.rand(2..5).times do
          k = pk('C0', 'C1', 'C2', 'C3', 'M0', 'M1', 'M2')
          ds = (k.start_with?('M') ? MS : MS.select { pct(60) }).map { |m| meth(m) }
          ds << "def nw#{@r.rand(2)}(x = 0) = [:nw, a(x)]" if pct(30)
          o << "module R#{@r.rand(2)}; refine(#{k}) do" << ds << 'end; end'
        end
      end
      o << 'OS = [C1.new, C2.new, C3.new, C0.new]'
      o.concat use('p') unless @ref
      if @ref
        o << 'using R0' if pct(60)
        o << 'using R1'
      end
      # the same modules mixed in again while their methods run, or after their lambdas were made
      @r.rand(1..3).times do |j|
        k, how = @r.rand(3), pk('l = OS[%d].q; %s; l.call', 'l = OS[%d].q; l.call; %s; l.call', 'OS[%d].rr { %s }', 'f = OS[%d].fq; f.resume; %s; f.resume', 'm = OS[%d].method(:rr); %s; m.call { }')
        o << "t('l#{j}') { #{format(how, k, "C#{@r.rand(4)}.#{pk('include', 'prepend')} M#{@r.rand(4)}")} }"
      end
      @r.rand(1..3).times do |j|
        o << pk("C#{@r.rand(1..3)}.#{pk('include', 'prepend')} M#{@r.rand(4)}", "class C#{@r.rand(1..3)}; #{meth(pk(*MS))}; end", "def (OS[#{@r.rand(3)}]).#{m = pk(*MS)}(x = 0, *y) = [:sing, #{sup.gsub('return', '')}]", "OS[#{@r.rand(3)}].extend(M#{@r.rand(4)})", "C#{@r.rand(1..3)}.class_eval { remove_method(:#{pk(*MS)}) rescue 0 }", "OS[#{@r.rand(3)}].singleton_class.prepend(M#{@r.rand(4)})", *(@ref ? ["module R#{@r.rand(2)}; refine(C#{@r.rand(4)}) { #{meth(pk(*MS))} }; end"] * 3 : []))
        o.concat use("s#{j}") unless @ref
      end
      o.concat use("z") if @ref
      "#{o.flatten.join("\n")}\n"
    end
  end
end
