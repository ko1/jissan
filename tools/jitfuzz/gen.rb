#!/usr/bin/env ruby
# frozen_string_literal: true
# jitfuzz generator: `ruby gen.rb SEED` prints one Ruby program, the same for the same seed.
# The program always ends, and what it prints depends on nothing but its text.
# See README.md for what is generated and why.

module JitFuzz
  # xorshift64: the programs must not depend on the Ruby that runs the generator
  class Rng
    M = (1 << 64) - 1
    def initialize(seed)
      @s = ((seed + 1) * 0x9E3779B97F4A7C15) & M
      @s = 0x2545F4914F6CDD1D if @s == 0
      8.times { nxt }
    end

    def nxt
      x = @s
      x ^= (x << 13) & M
      x ^= x >> 7
      x ^= (x << 17) & M
      @s = x
    end

    def int(n) = (nxt >> 11) % n
    def range(a, b) = a + int(b - a + 1)
    def pick(a) = a[int(a.size)]
    def pct(p) = int(1000) < p * 10
    # [[weight, value], ...]
    def weighted(tab)
      k = int(tab.sum { |w, _| w })
      tab.each { |w, v| return v if (k -= w) < 0 }
      tab.last[1]
    end
  end

  INT_SMALL = %w[0 1 2 3 4 5 7 10 -1 -2 -7 100 255 1000 -1000].freeze
  INT_EDGE = %w[
    4611686018427387903 4611686018427387904 -4611686018427387904 -4611686018427387905
    4611686018427387902 2305843009213693952 3037000500 -3037000500
    2147483647 2147483648 -2147483648 4294967296 1073741823 1073741824
    9223372036854775807 9223372036854775808 -9223372036854775808 18446744073709551616
    9007199254740992 9007199254740993 -9007199254740993
    1267650600228229401496703205376 -1267650600228229401496703205376
  ].freeze
  FLOATS = %w[
    0.0 -0.0 1.5 -2.5 0.1 3.0 0.5 1.0e308 -1.0e308 5.0e-324 1.0e-320 2.0e-310 1.0e100 1.0e20
    4611686018427387904.0 9007199254740993.0 Float::NAN Float::INFINITY -Float::INFINITY
    -4611686018427387904.0 4.611686018427387e18 -4.611686018427389e18 9007199254740992.0 -1.0
    Float::MAX Float::MIN Float::EPSILON 1.0e-5 123456.789 -1.0e-100
    1.0e300 1.0e-300 1.7272337110188889e-77 -1.7272337110188889e-77 1.7272337110188893e-77 1.0e-77
    2.315841784746324e77 2.3158417847463236e77 1.0e78 9007199254740992.0
  ].freeze
  # scales that take a Float out of the flonums in a few turns, and signs of zero
  FSCALE = %w[1.0e-30 1.0e30 -1.0e-40 0.5 -0.0 2.0 1.0e-77 -1.5 1.0e150].freeze
  MATH = [[60, 'sqrt'], [8, 'cbrt'], [8, 'hypot'], [5, 'sin'], [5, 'cos'], [5, 'log'], [4, 'exp'], [5, 'atan2']].freeze
  ODD = ['nil', 'true', 'false', '"ab"', '""', ':sym', '[1, 2]', '[]', '{1 => 2}', '(1..3)', '"7"', '[nil]'].freeze
  EXC = %w[ArgumentError TypeError RuntimeError E0 ZeroDivisionError RangeError KeyError IndexError StopIteration].freeze
  RESCUE = ['ZeroDivisionError', 'TypeError', 'NoMethodError', 'ZeroDivisionError, TypeError', 'ArgumentError',
            'StandardError', 'E0', 'RangeError', 'FloatDomainError', 'NameError', 'E0, NoMethodError'].freeze
  UNARY_ANY = %w[abs -@ floor ceil round truncate to_i itself magnitude].freeze
  # not bit_length: garuby's is written in Ruby and does not end once Integer#>> is redefined (found/)
  UNARY_INT = %w[succ pred size ~ ord].freeze
  UNARY_FLOAT = %w[to_f abs floor.to_f].freeze
  # results that are not numbers: only logged
  SINK = ['to_s', 'class', 'inspect', 'chr', 'hash.class', 'frozen?', 'dup', 'to_a', 'first', 'last', 'length',
          'empty?', 'to_sym', 'to_r.class', 'to_c.class', 'nan?', 'infinite?', 'coerce(1)', 'coerce(1.5)',
          'divmod(3)', 'divmod(-2.5)', 'step(2).class', 'equal?(1)', 'eql?(1)', 'eql?(1.0)', 'digits', 'to_s(2)',
          'zero?', 'nonzero?', 'integer?', 'finite?', 'positive?', 'even?', 'rationalize.class', 'instance_of?(Integer)',
          'kind_of?(Comparable)', 'respond_to?(:+)', 'method(:+).arity', 'then { |z| z }', 'singleton_methods',
          'instance_variables', 'nil?', '!', 'between?(0, 10)', 'object_id.class'].freeze
  # operators of Integer that the generated loops depend on to end: only wrapped, never replaced
  CONTROL_OPS = { '+' => '__o_add', '-' => '__o_sub', '<' => '__o_lt', '>' => '__o_gt', '<=' => '__o_le',
                  '>=' => '__o_ge', '==' => '__o_eq' }.freeze
  FREE_OPS = { '*' => '__o_mul', '/' => '__o_div', '%' => '__o_mod', '&' => '__o_and', '|' => '__o_or',
               '^' => '__o_xor', '<<' => '__o_shl', '>>' => '__o_shr', '**' => '__o_pow', '<=>' => '__o_cmp',
               '!=' => '__o_ne', '[]' => '__o_aref', 'succ' => '__o_succ', 'zero?' => '__o_zero',
               'abs' => '__o_abs', 'to_f' => '__o_to_f', '-@' => '__o_neg', 'even?' => '__o_even',
               'divmod' => '__o_divmod', 'coerce' => '__o_coerce', '===' => '__o_eqq' }.freeze
  FLOAT_OPS = { '+' => '__f_add', '-' => '__f_sub', '*' => '__f_mul', '/' => '__f_div', '%' => '__f_mod',
                '<' => '__f_lt', '>' => '__f_gt', '<=' => '__f_le', '>=' => '__f_ge', '==' => '__f_eq',
                '**' => '__f_pow', 'to_i' => '__f_to_i', 'abs' => '__f_abs', '-@' => '__f_neg',
                'to_f' => '__f_to_f', '!=' => '__f_ne',
                'nan?' => '__f_nan', 'floor' => '__f_floor', 'coerce' => '__f_coerce' }.freeze

  Fn = Struct.new(:name, :params, :sig, :cost, :yields, :rec, :opt, :splat, :kw, :maxd, :float)
  Ctx = Struct.new(:num, :arr, :hash, :str, :obj, :asg, :loop, :blk, :meth, :yielder, :nogrow, :counters, :catch,
                   :float, :procs, :depth, :fiber) do
    def fork(**kw)
      c = Ctx.new(*to_a.map { |x| x.is_a?(Array) ? x.dup : x })
      kw.each { |k, v| c[k] = v }
      c
    end
  end

  FCAP = 5000      # the most work units one call of a generated function may take
  MAXMULT = 400    # the most turns of nested loops in one function
  DRIVER_WORK = 250_000

  class Gen
    def initialize(seed, opts = {})
      @seed = seed
      @r = Rng.new(seed)
      @out = []
      @ind = 0
      @fns = []
      @classes = []
      @mcost = Hash.new(4)
      @fcap = FCAP
      @cost = 0
      @mult = 1
      @uid = 0
      @changes = 0
      @explosive = false
      @redef_int = false
      @redef_float = false
      @opts = opts
      # per program: which families are on (a program with fewer families reaches deeper into each)
      @f_iter = @r.pct(70)
      @f_obj = @r.pct(70)
      @f_exc = @r.pct(75)
      @f_float = @r.pct(60)
      @f_coll = @r.pct(70)
      @f_core = @r.pct(55)   # world changes on Integer / Float / core classes
      @f_odd = @r.pct(80)    # other types into the integer sites
      # other types from the first call on: sites whose profile is not Integer / Float before they are compiled
      @f_hostile = @f_odd && @r.pct(25)
      @f_self = @f_obj && @r.pct(40)
      @f_attr = @f_obj && @r.pct(30)
      @nglob = @r.range(1, 2)
    end

    def emit(s) = @out << ('  ' * @ind + s)

    def block(head, tail = 'end')
      emit(head)
      @ind += 1
      yield
      @ind -= 1
      emit(tail) if tail
    end

    def uid = (@uid += 1)

    # ---- literals -------------------------------------------------------------------------
    def int_lit
      @r.pct(88) ? @r.pick(INT_SMALL) : @r.pick(INT_EDGE)
    end

    def float_lit = @r.pct(60) ? @r.pick(%w[0.0 1.5 -2.5 0.1 3.0 0.5 2.0 10.0]) : @r.pick(FLOATS)

    def lit(ctx)
      if ctx.float && @f_float then @r.pct(75) ? float_lit : int_lit
      elsif @f_float && @r.pct(0.7) then float_lit
      else
        int_lit
      end
    end

    def neg_safe(l) = l.start_with?('-') ? "(#{l})" : l

    def str_lit = @r.pick(['"ab"', '"x"', '""', '"12"', '"abc def"', '"3.5"', '"z" * 3'])

    def value_of(kind, warm, flavor = :int)
      case kind
      when :num
        if warm
          case flavor
          when :int then @r.pick(%w[0 1 2 3 5 7 10 11 100 -1 -3 12 30])
          when :float then @r.pick(%w[0.0 1.5 2.0 -2.5 0.5 3.0 10.25])
          when :mixed then @r.pct(50) ? @r.pick(%w[1 2 3 7 10]) : @r.pick(%w[1.5 2.0 0.5])
          else @r.pick(INT_EDGE)
          end
        else
          @r.weighted([[30, :small], [30, :edge], [@f_float ? 30 : 5, :float]]).then do |k|
            k == :small ? @r.pick(INT_SMALL) : k == :edge ? @r.pick(INT_EDGE) : @r.pick(FLOATS)
          end
        end
      when :arr
        n = @r.range(0, 5)
        "[#{Array.new(n) { warm ? @r.pick(%w[0 1 2 3 5 7]) : value_of(:num, false) }.join(', ')}]"
      when :hash
        n = @r.range(0, 4)
        "{#{Array.new(n) { |i| "#{@r.pick([i.to_s, ":k#{i}", "\"s#{i}\""])} => #{warm ? i + 1 : value_of(:num, false)}" }.join(', ')}}"
      when :str then +str_lit
      when :obj
        @classes.empty? ? 'nil' : "$objs[#{@r.int(@nobjs)}]"
      end
    end

    def odd_value
      k = @r.pick(%i[num arr hash str obj odd odd])
      k == :odd ? @r.pick(ODD) : value_of(k, false)
    end

    # ---- expressions ----------------------------------------------------------------------
    def var(ctx) = ctx.num.empty? ? lit(ctx) : @r.pick(ctx.num)

    def leaf(ctx)
      case @r.int(100)
      when 0...62 then var(ctx)
      when 62...97 then lit(ctx)
      else @f_odd && @r.pct(@f_hostile ? 100 : 40) ? @r.pick(ODD) : var(ctx)
      end
    end

    def math(ctx, d)
      f = @r.weighted(MATH)
      a = num(ctx, d - 1)
      a = @r.pick(["#{a}.abs", "#{a}.to_r", "#{a}.to_i", "#{a}.to_f", "#{a}.to_f.abs", '-1', '-0.0', '4', '(2**70)', 'Rational(9, 4)', '0', '9007199254740993',
                   '4611686018427387904', 'Float::NAN', 'Float::INFINITY', '-1.0e-320', '1.0e300', '2.5e-320', 'nil']) if @r.pct(30)
      # (no receiver named Math: `include Math`)
      return "$minc.s(#{a})" if f == 'sqrt' && @r.pct(4)
      %w[hypot atan2].include?(f) ? "Math.#{f}(#{a}, #{num(ctx, d - 1)})" : "Math.#{f}(#{a})"
    end

    def num(ctx, d = 2)
      return leaf(ctx) if d <= 0 || @r.pct(28)
      return math(ctx, d) if @f_float && @r.pct(ctx.float ? 6 : 1.5)
      case @r.int(100)
      when 0...40
        op = @r.pick(ctx.float ? %w[+ + + + - - - * * / %] : %w[+ + + + - - - * / % % & | ^])
        return "(#{num(ctx, d - 1)} #{op} #{nonzero(ctx, d)})" if %w[/ %].include?(op)
        if op != '*' && @r.pct(7)
          a = num(ctx, d - 1)
          b = num(ctx, d - 1)
          return @r.pick(["#{a}.send(:#{op}, #{b})", "#{a}.public_send(:#{op}, #{b})", "#{a}.method(:#{op}).call(#{b})",
                          "(:#{op}).to_proc.call(#{a}, #{b})", "[#{a}, #{b}].inject(:#{op})", "#{a}.__send__(:#{op}, #{b})"])
        end
        if op == '*' && @r.pct(60)
          "(#{num(ctx, d - 1)} * #{neg_safe(lit(ctx))})"
        else
          @explosive = true if op == '*'
          "(#{num(ctx, d - 1)} #{op} #{num(ctx, d - 1)})"
        end
      when 40...45
        return num(ctx, d - 1) if ctx.float
        "(#{num(ctx, d - 1)} #{@r.pick(%w[<< >>])} #{@r.pick([0, 1, 2, 3, 8, 31, 32, 61, 62, 63, 64, 70])})"
      when 45...48
        @explosive = true
        "(#{num(ctx, d - 1)} ** #{@r.pick([0, 1, 2, 2, 3])})"
      when 48...55
        m = @r.pick(ctx.float ? UNARY_ANY + UNARY_FLOAT : UNARY_ANY + UNARY_INT)
        m == '-@' ? "(-#{num(ctx, d - 1)})" : m == '~' ? "(~#{num(ctx, d - 1)})" : "#{num(ctx, d - 1)}.#{m}"
      when 55...58
        m = @r.pick(ctx.float ? %w[fdiv pow div modulo remainder <=> clamp quo] : %w[pow div modulo remainder gcd lcm <=> [] clamp pow2 fdiv.to_i])
        a = num(ctx, d - 1)
        b = num(ctx, d - 1)
        case m
        when '<=>' then "((#{a} <=> #{b}) || 0)"
        when '[]' then "#{a}[#{@r.pick(['0', '1', '62', '63', '64', b])}]"
        when 'clamp' then "#{a}.clamp(#{@r.pick(['-5, 100', '0, 1', '0, 4611686018427387904', '-1.5, 2.5', '3, 3'])})"
        when 'pow' then "#{a}.pow(#{@r.pick([0, 1, 2, 3])})"
        when 'pow2' then "#{a}.pow(#{@r.pick([0, 1, 2, 3, 100])}, #{@r.pick([7, 1000, -5, 4611686018427387904])})"
        when 'fdiv.to_i' then "#{a}.fdiv(#{nonzero(ctx, d)}).to_i"
        when 'gcd', 'lcm' then "#{a}.#{m}(#{b})"
        else "#{a}.#{m}(#{nonzero(ctx, d)})"
        end
      when 58...64 then "(#{cond(ctx, d - 1)} ? #{num(ctx, d - 1)} : #{num(ctx, d - 1)})"
      when 64...74 then call(ctx, d) || num(ctx, d - 1)
      when 74...80 then coll_read(ctx, d)
      when 80...86 then obj_read(ctx, d)
      when 86...89
        ctx.yielder ? "yield(#{num(ctx, d - 1)}#{@r.pct(40) ? ", #{num(ctx, 0)}" : ''})" : num(ctx, d - 1)
      when 89...92
        if ctx.procs.empty? then num(ctx, d - 1)
        else
          q = @r.pick(ctx.procs)
          a = num(ctx, d - 1)
          @r.pick(["#{q}.call(#{a})", "#{q}.(#{a})", "#{q}[#{a}]", "#{q}.call(#{a}, #{num(ctx, 0)})"])
        end
      when 92...94 then "$g#{@r.int(@nglob)}"
      when 94...95
        @explosive = true
        k = @r.int(6)
        "($pr[#{k}] ? $pr[#{k}].call(#{num(ctx, d - 1)}) : 0)"
      when 95...97 then ctx.float ? "#{num(ctx, d - 1)}.to_f" : num(ctx, d - 1)
      else
        ctx.float ? "(#{num(ctx, d - 1)} #{@r.pick(%w[+ - * /])} #{neg_safe(float_lit)})" : num(ctx, d - 1)
      end
    end

    # the right side of a division: mostly a literal that is not zero
    def nonzero(ctx, d)
      return num(ctx, d - 1) if @r.pct(25)
      l = lit(ctx)
      %w[0 0.0 -0.0 Float::NAN].include?(l) ? '3' : neg_safe(l)
    end

    def cond(ctx, d = 1)
      case @r.int(100)
      when 0...55 then "(#{num(ctx, d)} #{@r.pick(%w[< < > <= >= == == !=])} #{num(ctx, d)})"
      when 55...62 then d > 0 ? "(#{cond(ctx, d - 1)} #{@r.pick(%w[&& ||])} #{cond(ctx, d - 1)})" : 'true'
      when 62...66 then "!#{cond(ctx, 0)}"
      when 66...78 then "#{num(ctx, d)}.#{@r.pick(ctx.float ? %w[zero? nil? integer? positive? negative? to_f.nan? to_f.finite? to_f.infinite?] : %w[zero? nil? even? odd? integer? positive? negative? zero?])}"
      when 78...84 then "#{num(ctx, d)}.is_a?(#{@r.pick(%w[Integer Float Numeric String Comparable NilClass Array])})"
      when 84...88 then "(#{@r.pick(%w[Integer Float Numeric String NilClass])} === #{num(ctx, d)})"
      when 88...91 then ctx.arr.empty? ? 'true' : "#{@r.pick(ctx.arr)}.#{@r.pick(['empty?', 'include?(1)', 'any?', 'frozen?'])}"
      when 91...93 then ctx.hash.empty? ? 'false' : "#{@r.pick(ctx.hash)}.key?(#{num(ctx, 0)})"
      when 93...95 then ctx.obj.empty? ? 'true' : "#{@r.pick(ctx.obj)}.respond_to?(:#{@r.pick(%w[m0 m1 a b zz +])})"
      when 95...97 then ctx.yielder || ctx.meth ? 'block_given?' : 'true'
      when 97...98 then "defined?(#{@r.pick(['$g0', '@a', 'zork', 'K0', 'yield', 'super'])})"
      else num(ctx, d)
      end
    end

    def small_index(ctx)
      case @r.int(10)
      when 0...4 then @r.pick(%w[0 1 2 3 -1 5]).to_s
      when 4...7 then ctx.counters.empty? ? '0' : @r.pick(ctx.counters)
      else "(#{num(ctx, 1)} & 7)"
      end
    end

    def coll_read(ctx, d)
      pool = []
      pool << :arr unless ctx.arr.empty?
      pool << :hash unless ctx.hash.empty?
      pool << :str unless ctx.str.empty?
      return num(ctx, d - 1) if pool.empty?
      case @r.pick(pool)
      when :arr
        a = @r.pick(ctx.arr)
        @r.weighted([[20, "#{a}[#{small_index(ctx)}]"], [30, "(#{a}[#{small_index(ctx)}] || 0)"], [20, "#{a}.size"], [5, "#{a}.length"], [5, "#{a}.first"],
                     [5, "#{a}.last"], [3, "#{a}[#{num(ctx, 1)}]"], [3, "#{a}.fetch(#{small_index(ctx)}, 0)"],
                     [3, "#{a}.at(#{small_index(ctx)})"], [3, "#{a}.count"], [3, "#{a}[#{small_index(ctx)}, 2].size"]])
      when :hash
        h = @r.pick(ctx.hash)
        k = @r.pick(['0', '1', ':k0', ':k1', '"s0"', num(ctx, 1), 'nil', '1.0', '2**64'])
        @r.weighted([[15, "#{h}[#{k}]"], [25, "(#{h}[#{k}] || 0)"], [20, "#{h}.size"], [20, "#{h}.fetch(#{k}, 0)"], [5, "#{h}.length"],
                     [5, "#{h}.keys.size"], [5, "#{h}.fetch(#{k})"]])
      when :str
        s = @r.pick(ctx.str)
        @r.weighted([[30, "#{s}.size"], [20, "#{s}.length"], [15, "#{s}[#{small_index(ctx)}].to_i"], [10, "#{s}.to_i"],
                     [5, "#{s}.ord"], [5, "#{s}.bytesize"], [5, "(#{s} + \"q\").size"],
                     [5, "\"\#{#{num(ctx, 1)}}\".size"]])
      end
    end

    def obj_read(ctx, d)
      return ctx.meth == :k ? @r.pick(%w[@a @b]) : num(ctx, d - 1) if ctx.obj.empty? || !@f_obj
      o = @r.pick(ctx.obj)
      @cost += @mult * @mcost.values.max.to_i
      a = num(ctx, d - 1)
      @r.weighted([[30, "#{o}.a"], [15, "#{o}.b"], [20, "#{o}.m0(#{a})"], [10, "#{o}.m1(#{a}, #{num(ctx, 0)})"],
                   [2, "(#{o} + #{a}).a"], [2, "(#{a} + #{o}).a"], [1, "(#{o} + #{a})"], [1, "(#{a} * #{o})"],
                   [1, "#{o}.zz(#{a})"], [2, "#{o}&.a"], [2, "#{o}.send(:m0, #{a})"], [2, "#{o}.public_send(:a)"], [1, "(#{a} - #{o})"]])
    end

    def args_for(g, ctx, d)
      as = g.params.map do |_, kind|
        kind = @r.pick(%i[num arr hash str obj]) if @f_odd && @r.pct(2)
        case kind
        when :num then num(ctx, [d - 1, 1].min)
        when :arr then ctx.arr.empty? || @r.pct(25) ? "[#{num(ctx, 0)}, #{num(ctx, 0)}, #{num(ctx, 0)}]" : @r.pick(ctx.arr)
        when :hash then ctx.hash.empty? || @r.pct(25) ? "{0 => #{num(ctx, 0)}, :k1 => #{num(ctx, 0)}}" : @r.pick(ctx.hash)
        when :str then ctx.str.empty? || @r.pct(25) ? str_lit : @r.pick(ctx.str)
        when :obj
          if !ctx.obj.empty? && @r.pct(70) then @r.pick(ctx.obj)
          elsif @classes.empty? then 'nil'
          else @r.pct(50) ? "$objs[#{@r.int(@nobjs)}]" : "#{@r.pick(@classes)}.new(#{num(ctx, 0)}, #{num(ctx, 0)})"
          end
        end
      end
      as[0] = @r.range(0, g.maxd).to_s if g.rec
      as << num(ctx, 0) if g.opt && @r.pct(50)
      if g.splat
        case @r.int(4)
        when 0 then as << num(ctx, 0) << num(ctx, 0)
        when 1 then as << "*[#{num(ctx, 0)}, #{num(ctx, 0)}]"
        when 2 then as << num(ctx, 0)
        end
      end
      if g.kw
        case @r.int(5)
        when 0 then as << "k: #{num(ctx, 0)}"
        when 1 then as << "**{k: #{num(ctx, 0)}}"
        when 2 then as << "k: #{num(ctx, 0)}, j: 1" if @r.pct(10)
        end
      end
      if @r.pct(1.5)
        @r.pct(50) ? as.pop : as.unshift('1')
      elsif !g.splat && !g.kw && !g.rec && g.params.size > 1 && @r.pct(4)
        as = ["*[#{as.join(', ')}]"]
      end
      as
    end

    # a call of an earlier function; nil when the work budget does not allow one
    def call(ctx, d)
      cands = @fns.select { |g| g.yields == 0 && @cost + @mult * g.cost <= @fcap }
      return nil if cands.empty?
      g = @r.pick(cands)
      @cost += @mult * g.cost
      @explosive = true
      "#{g.name}(#{args_for(g, ctx, d).join(', ')})"
    end

    def lim(e) = @explosive ? "__lim(#{e})" : e

    def rhs(ctx, d = 2)
      @explosive = false
      lim(num(ctx, d))
    end

    # ---- statements -----------------------------------------------------------------------
    def stmts(ctx, n)
      n.times { stmt(ctx) }
    end

    def loop_count
      room = [MAXMULT / @mult, (@fcap - @cost) / (@mult * 4)].min
      return nil if room < 2
      n = @r.weighted([[30, @r.range(1, 6)], [25, @r.range(28, 36)], [20, @r.range(40, 90)], [5, @r.range(100, 300)],
                       [20, @r.range(7, 27)]])
      [n, room].min
    end

    def stmt(ctx)
      @cost += @mult
      deep = ctx.depth >= 3
      tab = [[22, :assign], [12, :opassign], [deep ? 0 : 10, :if], [deep ? 0 : 9, :while],
             [deep || !@f_iter ? 0 : 7, :iter], [deep || !@f_exc ? 0 : 6, :rescue], [4, :ret], [@f_coll ? 7 : 0, :coll],
             [@f_obj ? 5 : 0, :obj], [3, :callstmt], [@f_exc ? 2 : 0, :raise], [3, :masgn], [3, :glob],
             [deep ? 0 : 3, :case], [deep ? 0 : 3, :yieldcall], [ctx.loop ? 6 : 0, :loopctl], [ctx.blk ? 6 : 0, :blkctl],
             [ctx.catch ? 5 : 0, :throw], [ctx.counters.empty? ? 0 : 3, :change], [deep || !@f_exc ? 0 : 2, :catch],
             [2, :rescue_mod], [2, :orasgn], [3, :sink], [ctx.meth == true ? 2 : 0, :sink2], [deep || !@f_iter ? 0 : 2, :enum],
             [deep || !@f_iter || ctx.fiber ? 0 : 2, :fiber], [ctx.fiber ? 8 : 0, :fyield], [2, :closure],
             [deep || !@f_float ? 0 : ctx.float ? 9 : 4, :floop], [deep || !@f_float ? 0 : ctx.float ? 7 : 3, :fflow], [ctx.yielder && !deep ? 14 : 0, :tryyield]]
      send(:"st_#{@r.weighted(tab)}", ctx)
    end

    def target(ctx) = @r.pick(ctx.asg)

    def st_assign(ctx) = emit("#{target(ctx)} = #{rhs(ctx)}")

    def st_opassign(ctx)
      op = @r.pick(ctx.float ? %w[+ + + + - - * /] : %w[+ + + + - - * | ^ & << >> % /])
      v = target(ctx)
      case op
      when '*' then emit("#{v} *= #{neg_safe(lit(ctx))}")
      when '<<', '>>' then emit("#{v} #{op}= #{@r.pick([1, 2, 3, 8, 31, 62])}")
      else
        @explosive = false
        e = num(ctx, 1)
        @explosive ? emit("#{v} = __lim(#{v} #{op} #{e})") : emit("#{v} #{op}= #{e}")
      end
    end

    def st_sink(ctx) = emit("$log << (#{num(ctx, 1)}.#{@r.pick(SINK)} rescue :err) if $log.size < 40")

    def st_enum(ctx)
      # an external enumerator is a fiber: far from free
      return st_assign(ctx) if @cost + @mult * 60 > @fcap
      @cost += @mult * 60
      en = "en#{uid}"
      src = @r.pick(["[#{num(ctx, 0)}, #{num(ctx, 0)}, #{num(ctx, 0)}].each", '(1..3).each', '2.times',
                     "[#{num(ctx, 0)}, #{num(ctx, 0)}].map", '[5, 6, 7].each_with_index', '3.downto(1)'])
      emit("#{en} = #{src}")
      nx = src.include?('with_index') ? "#{en}.next.sum" : "#{en}.next"
      v = target(ctx)
      emit("#{v} = __lim(#{Array.new(@r.range(1, 4)) { @r.pct(15) ? "#{en}.peek" : nx }.join(" #{@r.pick(%w[+ - ^])} ")})")
      emit("#{v} = __lim(#{v} + #{en}.size)") if @r.pct(20)
    end

    def st_fiber(ctx)
      return st_assign(ctx) if @cost + @mult * 80 > @fcap
      @cost += @mult * 80
      fb = "fb#{uid}"
      u = "u#{uid}"
      block("#{fb} = Fiber.new do |#{u}|") do
        c = ctx.fork(fiber: true, blk: nil, loop: false, meth: false, catch: nil)
        c.num << u
        c.depth += 1
        stmts(c, @r.range(1, 4))
        emit(rhs(c, 1))
      end
      v = target(ctx)
      # a fiber left suspended keeps its stack: always run it to its end
      block('begin') do
        emit("#{v} = __lim(#{fb}.resume(#{num(ctx, 1)}))")
        @r.range(0, 3).times { emit("#{v} = __lim(#{v} #{@r.pick(%w[+ - ^])} #{fb}.resume(#{num(ctx, 1)}))#{@r.pct(70) ? " if #{fb}.alive?" : ''}") }
        @ind -= 1
        emit('ensure')
        @ind += 1
        emit("#{fb}.resume(0) while #{fb}.alive?")
      end
    end

    def st_fyield(ctx) = emit("#{target(ctx)} = __lim(Fiber.yield(#{rhs(ctx, 1)}))")

    def st_closure(ctx)
      v = target(ctx)
      return st_assign(ctx) if v.start_with?('@')
      body = @r.pick(["#{v} = __lim(#{v} + z)", "__lim(#{v} * z)", "#{v} = z", "__lim(z - #{num(ctx, 1)})", "[#{v}, z].max"])
      emit("$pr << #{@r.pick(['proc { |z|', 'lambda { |z|', '->(z) {'])} #{body} } if $pr.size < 6")
    end

    def st_sink2(ctx)
      emit("$log << #{@r.pick(['__bt', '__method__', "binding.local_variable_get(:#{ctx.asg.first.to_s.delete('@')})", 'block_given?', 'local_variables.size', 'self.class'])} if $log.size < 40")
    end

    def st_orasgn(ctx) = emit("#{target(ctx)} #{@r.pick(%w[||= &&=])} #{rhs(ctx, 1)}")

    def st_rescue_mod(ctx) = emit("#{target(ctx)} = (#{rhs(ctx)} rescue #{lit(ctx)})")

    def st_masgn(ctx)
      a = target(ctx)
      b = target(ctx)
      return st_assign(ctx) if a == b
      case @r.int(3)
      when 0 then emit("#{a}, #{b} = #{b}, #{rhs(ctx, 1)}")
      when 1 then emit("#{a}, #{b} = #{rhs(ctx, 1)}.divmod(#{nonzero(ctx, 1)})")
      else emit("#{a}, #{b} = [#{rhs(ctx, 1)}, #{rhs(ctx, 1)}]")
      end
    end

    def st_glob(ctx)
      g = "$g#{@r.int(@nglob)}"
      emit("#{g} = __lim(#{g} #{@r.pick(%w[+ - ^])} #{num(ctx, 1)})")
    end

    def nested(ctx, n, **kw)
      c = kw.empty? ? ctx : ctx.fork(**kw)
      c.depth += 1
      stmts(c, n)
      c.depth -= 1 if c.equal?(ctx)
    end

    def st_if(ctx)
      kw = @r.pct(15) ? 'unless' : 'if'
      block("#{kw} #{cond(ctx)}") do
        nested(ctx, @r.range(1, 3))
        if @r.pct(45)
          @ind -= 1
          emit(kw == 'if' && @r.pct(25) ? "elsif #{cond(ctx)}" : 'else')
          @ind += 1
          nested(ctx, @r.range(1, 2))
        end
      end
    end

    def st_case(ctx)
      block("case #{num(ctx, 1)}") do
        @r.range(1, 3).times do
          @ind -= 1
          emit("when #{@r.pick([int_lit, 'Integer', 'Float', 'nil', '1..5', "#{int_lit}, #{int_lit}", 'String', 'Numeric', '0', '1'])}")
          @ind += 1
          nested(ctx, 1)
        end
        if @r.pct(60)
          @ind -= 1
          emit('else')
          @ind += 1
          nested(ctx, 1)
        end
      end
    end

    def st_while(ctx)
      n = loop_count or return st_assign(ctx)
      i = "i#{uid}"
      style = @r.weighted([[50, :while], [10, :until], [10, :down], [8, :dowhile], [8, :true], [@f_iter ? 8 : 0, :loop]])
      emit(style == :down ? "#{i} = #{n}" : "#{i} = 0")
      head, first = case style
                    when :while then ["while #{i} < #{n}", "#{i} += 1"]
                    when :until then ["until #{i} >= #{n}", "#{i} += 1"]
                    when :down then ["while #{i} > 0", "#{i} -= 1"]
                    when :dowhile then ['begin', "#{i} += 1"]
                    when :true then ['while true', "#{i} += 1"]
                    when :loop then ['loop do', "#{i} += 1"]
                    end
      old = @mult
      @mult *= n
      block(head, style == :dowhile ? "end while #{i} < #{n}" : 'end') do
        emit(first)
        emit("break if #{i} > #{n}") if %i[true loop].include?(style)
        c = ctx.fork(loop: style != :loop, blk: style == :loop ? :plain : ctx.blk)
        c.num << i
        c.counters << i
        c.depth += 1
        stmts(c, @r.range(1, 4))
      end
      @mult = old
    end

    # A `while` that turns Floats in locals (mandelbrot's inner loop, or a scaling that leaves
    # the flonums): the locals are read after it, and in some by a `rescue`, `binding`, a block
    # or the backtrace of an exception raised in a turn.
    def st_floop(ctx)
      n = loop_count or return st_assign(ctx)
      u = uid
      i, x, y, cx, cy = %w[i zr zi cr ci].map { |v| "#{v}#{u}" }
      start = -> { @r.pct(55) ? float_lit : @r.pct(60) ? "#{num(ctx, 1)}.to_f" : num(ctx, 1) }
      emit("#{x} = #{start.call}")
      emit("#{y} = #{start.call}")
      emit("#{cx} = #{@r.pct(70) ? @r.pick(%w[0.25 -0.5 0.0 -1.5 0.3 1.0e-3]) : num(ctx, 1)}")
      emit("#{cy} = #{@r.pct(70) ? @r.pick(%w[0.5 -0.25 0.0 0.1 -0.0 2]) : num(ctx, 1)}")
      emit("#{i} = 0")
      guard = @r.weighted([[45, :none], [25, :rescue], [15, :ensure], [15, :block]])
      at = @r.pick([1, 2, 3, 5, 29, 30, 31, 33, 40])
      old = @mult
      @mult *= n
      body = lambda do
        block("while #{i} < #{n}") do
          emit("#{i} += 1")
          case @r.int(100)
          when 0...50
            t = "tr#{u}"
            emit("#{t} = #{x} * #{x} - #{y} * #{y} + #{cx}")
            emit("#{y} = 2.0 * #{x} * #{y} + #{cy}")
            emit("#{x} = #{t}")
            emit("break if #{x} * #{x} + #{y} * #{y} > #{@r.pick(%w[4.0 4.0 1.0e300 1.0e-300])}") if @r.pct(60)
          when 50...75
            emit("#{x} = #{x} * #{neg_safe(@r.pick(FSCALE))}#{@r.pct(40) ? " + #{cx}" : ''}")
            emit("#{y} = #{y} #{@r.pick(%w[+ - * /])} #{x}")
          else
            emit("#{x} = (#{x} + #{y}) #{@r.pick(%w[* / -])} #{neg_safe(float_lit)}")
            emit("#{y} = #{y} #{@r.pick(%w[+ - *])} #{cy} #{@r.pick(%w[+ - *])} #{i}")
          end
          if @r.pct(45)
            what = @r.weighted([
              [20, "$log << binding.local_variable_get(:#{@r.pick([x, y])}) if $log.size < 40"],
              [15, "$log << [#{x}, #{y}].map { |q| q.equal?(#{x}) } if $log.size < 40"],
              [20, "raise E0, \"f\#{#{x}}\""],
              [15, "#{target(ctx)} = #{x}"],
              [10, "#{x} = #{num(ctx, 1)}"],
              [10, "$log << #{x}.#{@r.pick(SINK)} if $log.size < 40"],
              [10, "[1].each { $log << #{y} if $log.size < 40 }"],
            ])
            block("if #{i} == #{at}") { emit(what) }
          end
        end
      end
      case guard
      when :none then body.call
      when :block then block('1.times do') { body.call }
      else
        block('begin') do
          body.call
          @ind -= 1
          emit(guard == :rescue ? 'rescue => fe' : 'ensure')
          @ind += 1
          emit("$log << __sh([#{'fe.class, ' if guard == :rescue}#{x}, #{y}, #{i}]) if $log.size < 40")
        end
      end
      @mult = old
      emit("$log << __sh([#{x}, #{y}]) if $log.size < 40") if @r.pct(50)
      emit("#{target(ctx)} = #{@r.pick([x, y, "#{x} + #{y}", "(#{x} <=> #{y})", "#{x}.to_s.size"])}")
    end

    # Floats that go round a loop and are read as objects after it, that meet an Integer where
    # two branches join, that are passed, returned, kept in an ivar and in an Array (is it the
    # same object everywhere?), and a Float with an Integer at the edge of what a double holds.
    def st_fflow(ctx)
      n = loop_count or return st_assign(ctx)
      u = uid
      a, b, s, i, arr = %w[fa fb fs fi fr].map { |v| "#{v}#{u}" }
      big = -> { @r.pick(%w[9007199254740992 9007199254740993 -9007199254740993 9007199254740991 4611686018427387903 -4611686018427387904 4611686018427387904 2**62 3 1 0 -1]) }
      emit("#{a} = #{@r.pct(60) ? float_lit : "#{num(ctx, 1)}.to_f"}")
      emit("#{b} = #{cond(ctx)} ? #{a} #{@r.pick(%w[* + -])} #{neg_safe(float_lit)} : #{@r.pct(60) ? int_lit : neg_safe(float_lit)}")
      emit("#{s} = #{@r.pick(['0.0', a, "#{a} * 1.0", '0', b])}")
      emit("#{i} = 0")
      at = @r.pick([1, 2, 3, 29, 30, 31])
      old = @mult
      @mult *= n
      block("while #{i} < #{n}") do
        emit("#{i} += 1")
        emit("#{s} = #{s} #{@r.pick(%w[+ - *])} #{b} #{@r.pick(%w[* / + -])} #{@r.weighted([[35, i], [25, neg_safe(float_lit)], [20, "(#{big.call})"], [20, a]])}")
        emit("#{b} = #{@r.weighted([[40, "#{b} * 0.5"], [20, "#{s} - #{a}"], [20, "#{i} * #{a}"], [20, "#{a} / (#{big.call})"]])}") if @r.pct(50)
        if @r.pct(40)
          what = @r.weighted([[30, "#{b} = #{@r.pick([int_lit, s, "#{s} * 2.0", 'nil.to_a.size'])}"], [20, "#{arr} = [#{s}, #{b}, #{s}]"], [20, "@fv#{u} = #{s}"],
                              [15, "$log << __fid(#{s}, #{s}) if $log.size < 40"], [15, "#{target(ctx)} = __fret(#{s}, #{i})"]])
          block("if #{i} == #{at}") { emit(what) }
        end
      end
      @mult = old
      emit("$log << __sh([[#{a}, #{neg_safe(@r.pick(FSCALE))}], [#{@r.pick(%w[1.0e40 -3.0e39])}, 1.0e40], [#{a}, #{b}]].map { |x, y| __ftf(x, y, #{@r.pick([0, 1, 1, 2])}, #{@r.pick([0, 0, 1])}, #{@r.pick(%w[0 1 4611686018427387903])}) }) if $log.size < 40") if @r.pct(40)
      emit("#{arr} = [#{s}, #{a}, #{s}, #{b}]")
      emit("@fv#{u} = #{s}")
      emit("$log << __sh([#{arr}[0].equal?(#{s}), #{arr}[2].equal?(#{arr}[0]), @fv#{u}.equal?(#{s}), __fid(#{s}, #{s}), __fid(#{a}, #{arr}[1])]) if $log.size < 40")
      m = big.call
      emit("$log << __sh([#{s}, #{b}, (#{s} + (#{m}) rescue :e), ((#{m}) * #{a} rescue :e), ((#{m}) - #{s} rescue :e), (#{a} / (#{m}) rescue :e), (#{a} < (#{m}) rescue :e), ((#{m}) <= #{s} rescue :e), (#{a} == (#{m}) rescue :e)]) if $log.size < 40")
      emit("#{target(ctx)} = #{@r.pick(["__fret(#{s}, #{@r.pick(%w[nil 1])})", "__fret(#{a}, 1)", "#{arr}[#{@r.int(4)}]", "@fv#{u}", "(#{s} <=> #{b})"])}")
    end

    def st_loopctl(ctx)
      emit("#{@r.pick(%w[break next break])} if #{cond(ctx)}")
    end

    def st_blkctl(ctx)
      k = @r.weighted([[40, 'next'], [35, 'break'], [ctx.meth ? 25 : 0, 'return']])
      if ctx.blk == :plain || @r.pct(30) then emit("#{k} if #{cond(ctx)}")
      else emit("#{k} #{rhs(ctx, 1)} if #{cond(ctx)}")
      end
    end

    def st_ret(ctx)
      return st_assign(ctx) unless ctx.meth
      emit("return #{rhs(ctx, 1)} if #{cond(ctx)}")
    end

    def st_raise(ctx)
      e = @r.pick(EXC)
      form = @r.pick(["raise #{e}, \"boom\"", "raise #{e}", "raise #{e}.new(\"b\#{#{num(ctx, 0)}}\")", 'raise "plain"'])
      emit("#{form} if #{cond(ctx)}")
    end

    def st_rescue(ctx)
      style = @r.weighted([[50, :plain], [25, :ensure], [25, :retry]])
      n = "n#{uid}"
      emit("#{n} = 0") if style == :retry
      block('begin') do
        if style == :retry
          emit("#{n} += 1")
          emit(@r.pct(50) ? "raise E0, \"again\" if #{n} < #{@r.range(2, 4)}" : "#{target(ctx)} = 10 / (#{@r.range(2, 3)} - #{n})")
        end
        nested(ctx, @r.range(1, 3))
        @ind -= 1
        ev = "e#{uid}"
        emit(style == :retry ? "rescue StandardError => #{ev}" : @r.pct(20) ? "rescue => #{ev}" : "rescue #{@r.pick(RESCUE)} => #{ev}")
        @ind += 1
        emit("retry if #{n} < 4") if style == :retry
        case @r.int(4)
        when 0 then emit("#{target(ctx)} = #{ev}.message.size")
        when 1 then emit("$log << #{ev}.class if $log.size < 40")
        when 2 then emit("raise if #{cond(ctx)}")
        else nested(ctx, 1)
        end
        if style != :plain && @r.pct(60) || style == :ensure
          if @r.pct(25)
            @ind -= 1
            emit('else')
            @ind += 1
            nested(ctx, 1)
          end
          @ind -= 1
          emit('ensure')
          @ind += 1
          emit("#{target(ctx)} = #{rhs(ctx, 1)}")
          emit("$g0 = __lim($g0 + 1)") if @r.pct(40)
        end
      end
    end

    # A `yield` in a `begin` whose handler reads a local that nothing else reads then: a
    # constant (no machine register holds it) or a value, maybe assigned again after the
    # `yield`.  (Where blocks raise: `blk_raise`.)
    def st_tryyield(ctx)
      v = "y#{uid}"
      w = target(ctx)
      emit("#{v} = #{@r.pick([lit(ctx), ':s', 'nil', 'true', num(ctx, 1), num(ctx, 1), '1.5', '-0.0'])}")
      emit("#{v} = #{lit(ctx)} if #{cond(ctx, 0)}") if @r.pct(30)
      block('begin') do
        emit("#{w} = __lim(yield(#{num(ctx, 0)}))")
        if @r.pct(50)
          emit("#{v} = #{lit(ctx)}")
          emit("yield(#{num(ctx, 0)}, #{num(ctx, 0)})")
        end
        @ind -= 1
        k = @r.int(4)
        emit(k == 0 ? 'ensure' : "rescue#{@r.pick(['', ' => e0', ' E0, StandardError'])}")
        @ind += 1
        emit("$log << __iv(#{v}) if $log.size < 60")
        emit("#{w} = #{v}") if k == 1
        if k == 2
          @ind -= 1
          emit('ensure')
          @ind += 1
          emit("$log << [__iv(#{v})] if $log.size < 60")
        end
      end
      emit("#{w} = 1 unless #{w}.is_a?(Numeric)") if @r.pct(70)
    end

    # in a block given to a function that yields
    def blk_raise(ps)
      return unless @f_exc && @r.pct(40)
      emit("raise #{@r.pick(['E0', 'ArgumentError', '"blk"'])} if #{ps[0]}.is_a?(Integer) && #{ps[0]} % #{@r.range(2, 7)} == #{@r.int(3)}")
    end

    def st_catch(ctx)
      v = target(ctx)
      tag = ":t#{uid}"
      block("#{v} = catch(#{tag}) do") do
        c = ctx.fork(catch: tag, blk: nil, loop: false)
        c.depth += 1
        stmts(c, @r.range(1, 3))
        emit(num(ctx, 1))
      end
      emit("#{v} = __lim(#{v})")
    end

    def st_throw(ctx) = emit("throw #{ctx.catch}, #{rhs(ctx, 1)} if #{cond(ctx)}")

    def st_coll(ctx)
      kinds = []
      kinds << :arr unless ctx.arr.empty?
      kinds << :hash unless ctx.hash.empty?
      kinds << :str unless ctx.str.empty?
      return st_assign(ctx) if kinds.empty?
      case @r.pick(kinds)
      when :arr
        a = @r.pick(ctx.arr)
        k = @r.weighted([[40, :aset], [ctx.nogrow ? 0 : 35, :push], [10, :pop], [5, :opaset]])
        case k
        when :aset then emit("#{a}[#{small_index(ctx)}] = #{rhs(ctx, 1)}")
        when :push then emit(@r.pct(80) ? "#{a} << #{rhs(ctx, 1)}" : "#{a}.push(#{rhs(ctx, 1)})")
        when :pop then emit("#{target(ctx)} = #{a}.#{@r.pick(%w[pop shift])} || 0")
        when :opaset
          i = small_index(ctx)
          emit("#{a}[#{i}] = __lim((#{a}[#{i}] || 0) + #{num(ctx, 1)})")
        end
      when :hash
        h = @r.pick(ctx.hash)
        key = @r.pick(['0', '1', ':k0', ':k1', '"s0"', "(#{num(ctx, 1)} & 15)", small_index(ctx)])
        if ctx.nogrow then emit("#{target(ctx)} = #{h}.size")
        elsif @r.pct(70) then emit("#{h}[#{key}] = #{rhs(ctx, 1)}")
        else emit("#{h}[#{key}] = __lim((#{h}[#{key}] || 0) + #{num(ctx, 1)})")
        end
      when :str
        s = @r.pick(ctx.str)
        if ctx.nogrow then emit("#{target(ctx)} = #{s}.size")
        else emit(@r.pick(["#{s} << \"y\"", "#{s} << #{str_lit}", "#{s} << (#{num(ctx, 0)} & 127)", "#{s}[0] = \"Z\""]))
        end
      end
    end

    def st_obj(ctx)
      if ctx.meth == :k && @r.pct(60)
        emit("#{@r.pick(%w[@a @b])} = #{rhs(ctx, 1)}")
      elsif ctx.obj.empty? then st_assign(ctx)
      else
        o = @r.pick(ctx.obj)
        case @r.int(4)
        when 0, 1 then emit("#{o}.#{@r.pick(%w[a b])} = #{rhs(ctx, 1)}")
        when 2 then emit("#{o}.a = __lim(#{o}.a + #{num(ctx, 1)})")
        else emit("#{o}.b #{@r.pick(%w[+= -= ||=])} #{lit(ctx)}")
        end
      end
    end

    def st_callstmt(ctx)
      @explosive = false
      c = call(ctx, 2)
      emit(c || "#{target(ctx)} = #{rhs(ctx)}")
    end

    def blk_params(n) = Array.new(n) { "u#{uid}" }

    # the body of a block: its statements, then its value
    def blk_body(ctx, ps, times, **kw)
      old = @mult
      @mult = [@mult * times, 1].max
      c = ctx.fork(blk: :value, loop: false, **kw)
      c.num.concat(ps)
      c.depth += 1
      stmts(c, @r.range(0, 3))
      emit(rhs(c, 1))
      @mult = old
    end

    def st_iter(ctx)
      n = loop_count or return st_assign(ctx)
      n = [n, 60].min
      v = target(ctx)
      src = if !ctx.arr.empty? && @r.pct(60) then "#{@r.pick(ctx.arr)}.first(8)"
            else "[#{Array.new(@r.range(1, 4)) { num(ctx, 0) }.join(', ')}]"
            end
      m = [n, 8].min
      kind = @r.weighted([[14, :times], [6, :upto], [5, :downto], [5, :step], [7, :range], [12, :each], [8, :ewi],
                          [8, :map], [6, :select], [9, :inject], [5, :sum], [4, :count], [4, :find], [4, :anyall],
                          [3, :hash_each], [3, :each_char], [3, :proc_each], [3, :tap], [3, :ewo], [3, :minmax]])
      head, np, times, post =
        case kind
        when :times then ["#{n}.times do", 1, n, nil]
        when :upto then ["1.upto(#{n}) do", 1, n, nil]
        when :downto then ["#{n}.downto(1) do", 1, n, nil]
        when :step then ["1.step(#{n}, #{@r.range(1, 3)}) do", 1, n, nil]
        when :range then ["(#{@r.pick(%w[0 1])}#{@r.pick(%w[.. ...])}#{n}).each do", 1, n, nil]
        when :each then ["#{src}.each do", 1, m, nil]
        when :ewi then ["#{src}.each_with_index do", 2, m, nil]
        when :ewo then ["#{v} = #{src}.each_with_object([0]) do", 2, m, "#{v} = #{v}.size"]
        when :map then ["#{v} = #{src}.#{@r.pick(%w[map collect flat_map])} do", 1, m, "#{v} = __lim(#{v}.#{@r.pick(%w[size first last])} || 0)"]
        when :select then ["#{v} = #{src}.#{@r.pick(%w[select reject filter partition])} do", 1, m, "#{v} = #{v}.size"]
        when :inject then ["#{v} = #{src}.inject(#{@r.pct(70) ? lit(ctx) : ''}) do", 2, m, "#{v} = __lim(#{v})"]
        when :sum then ["#{v} = #{src}.sum do", 1, m, "#{v} = __lim(#{v})"]
        when :count then ["#{v} = #{src}.count do", 1, m, nil]
        when :find then ["#{v} = #{src}.#{@r.pick(%w[find detect find_index index])} do", 1, m, "#{v} = __lim(#{v} || 0)"]
        when :anyall then ["#{v} = #{src}.#{@r.pick(%w[any? all? none? one?])} do", 1, m, "#{v} = #{v} ? 1 : 0"]
        when :minmax then ["#{v} = #{src}.#{@r.pick(%w[max_by min_by sort_by])} do", 1, m, "#{v} = __lim(#{v}.is_a?(Array) ? #{v}.size : (#{v} || 0))"]
        when :hash_each
          h = ctx.hash.empty? ? '{1 => 2, :k => 3}' : "#{@r.pick(ctx.hash)}.to_a.first(8)"
          ["#{h}.each do", 2, m, nil]
        when :each_char then ["#{ctx.str.empty? ? '"abc"' : "#{@r.pick(ctx.str)}[0, 8]"}.each_char do", 0, m, nil]
        when :proc_each then ["#{src}.each(&(proc do", 1, m, nil]
        when :tap then ["#{v} = #{num(ctx, 1)}.#{@r.pick(%w[tap then])} do", 1, 1, "#{v} = __lim(#{v})"]
        end
      ps = blk_params(np)
      head += " |#{ps.join(', ')}|" unless ps.empty?
      block(head, kind == :proc_each ? 'end))' : 'end') do
        nogrow = %i[each ewi map select inject sum count find anyall hash_each ewo minmax].include?(kind)
        kw = { nogrow: ctx.nogrow || nogrow }
        kw[:meth] = false if kind == :proc_each && ctx.meth.nil?
        blk_body(ctx, ps, times, **kw)
      end
      emit(post) if post
    end

    def st_yieldcall(ctx)
      cands = @fns.select { |g| g.yields > 0 && @cost + @mult * (g.cost + g.yields * 6) <= @fcap }
      return st_assign(ctx) if cands.empty?
      g = @r.pick(cands)
      @cost += @mult * g.cost
      v = target(ctx)
      as = args_for(g, ctx, 1).join(', ')
      if !ctx.procs.empty? && @r.pct(15)
        emit("#{v} = __lim(#{g.name}(#{as}#{as.empty? ? '' : ', '}&#{@r.pick(ctx.procs)}))")
        return
      end
      ps = blk_params(@r.range(1, 2))
      block("#{v} = #{g.name}(#{as}) do |#{ps.join(', ')}|") do
        blk_raise(ps)
        blk_body(ctx, ps, g.yields)
      end
      emit("#{v} = __lim(#{v})")
    end

    # ---- changes of the world -------------------------------------------------------------
    def simple_expr(vars, float: false)
      c = Ctx.new(vars, [], [], [], [], [], false, nil, true, false, false, [], nil, float, [], 0)
      saved = [@cost, @fns]
      @fns = []
      e = num(c, 2)
      @cost, @fns = saved
      "__lim(#{e})"
    end

    def change_code
      tab = [[@fns.empty? ? 0 : 18, :fn], [@classes.empty? ? 0 : 22, :klass], [@f_core ? 26 : 0, :int], [@f_core && @f_float ? 18 : 0, :float],
             [@f_core ? 8 : 0, :core], [4, :glob], [3, :gc], [@f_float ? 16 : 0, :math]]
      case @r.weighted(tab)
      when :fn
        g = @r.pick(@fns)
        h = @r.pick(@fns)
        if @r.pct(15) && h.sig == g.sig && h.yields == g.yields
          ["Object.class_eval { alias_method :#{g.name}, :#{h.name} }"]
        else
          ["Object.class_eval { def #{g.name}#{g.sig} = #{simple_expr(g.params.select { |_, k| k == :num }.map(&:first))} }"]
        end
      when :klass
        k = @r.pick(@classes)
        o = "$objs[#{@r.int(@nobjs)}]"
        @r.weighted([
          [14, ["#{k}.class_eval { def m0(x) = #{simple_expr(%w[x @a @b])} }"]],
          [8, ["#{k}.class_eval { def m1(x, y) = #{simple_expr(%w[x y @a])} }"]],
          [8, ["#{k}.class_eval { remove_method :#{@r.pick(%w[m0 m1 a])} } rescue $log << :rm"]],
          [6, ["#{k}.class_eval { undef_method :#{@r.pick(%w[m0 m1 b +])} }"]],
          [10, ["#{k}.prepend(MP)"]],
          [5, ["#{k}.include(MI)"]],
          [8, ["def (#{o}).m0(x) = #{simple_expr(%w[x @a])}"]],
          [5, ["def (#{o}).a = 77"]],
          [5, ["#{o}.extend(MP)"]],
          [6, ["#{o}.freeze"]],
          [6, ["#{k}.class_eval { def a = #{simple_expr(%w[@a @b])} }"]],
          [5, ["#{k}.class_eval { def a=(v); @b = v; end }"]],
          [6, ["#{k}.class_eval { def method_missing(n, *r) = n == :nope ? super : [n, r.size] }"]],
          [4, ["#{k}.class_eval { def respond_to_missing?(n, p = false) = true }"]],
          [5, ["#{k}.class_eval { def +(o) = #{simple_expr(%w[@a @b])} }"]],
          [4, ["#{k}.class_eval { def coerce(n) = [n, #{simple_expr(%w[@a])}] }"]],
          [4, ["#{k}.class_eval { attr_accessor :a, :b }"]],
          [3, ["#{k}.class_eval { def ==(o) = true }"]],
          [3, ["#{o}.instance_variable_set(:@a, #{odd_value})"]],
          [3, ["#{o}.instance_variable_set(:@c#{uid}, 1)"]],
        ])
      when :int
        @redef_int = @no_oracle = true
        if @r.pct(35)
          op, al = @r.pick(CONTROL_OPS.to_a)
          body = if %w[+ -].include?(op) && @r.pct(35) then "#{al}(o).#{al}(1)"
                 else "($tc = $tc.__o_add(1); #{al}(o))"
                 end
          k = @r.weighted([[70, "Integer.class_eval { def #{op}(o) = #{body} }"],
                           [20, "Integer.prepend(Module.new { def #{op}(o) = ($tc = $tc.__o_add(1); super) })"],
                           [10, "Integer.class_eval { alias_method :#{op}, :#{al} }"]])
          [k]
        else
          op = @r.pct(12) ? 'to_f' : @r.pick(FREE_OPS.keys)
          al = FREE_OPS[op]
          ar = %w[succ zero? abs to_f -@ even?].include?(op) ? '' : '(o)'
          call = ar.empty? ? al : "#{al}(o)"
          other = @r.pick(%w[__o_add __o_sub __o_mul __o_and])
          [@r.weighted([
            [20, "Integer.class_eval { def #{op}#{ar} = ($tc = $tc.__o_add(1); #{call}) }"],
            [20, "Integer.class_eval { def #{op}#{ar} = #{@r.pick(%w[0 1 3 7 -1 nil 2.5 :s self])} }"],
            [15, ar.empty? ? "Integer.class_eval { def #{op} = __o_add(1) }" : "Integer.class_eval { def #{op}(o) = #{other}(o) }"],
            [10, "Integer.class_eval { def #{op}#{ar} = raise(E0, \"redef\") }"],
            [12, "Integer.class_eval { undef_method :#{op} }"],
            [8, "Integer.class_eval { remove_method :#{op} } rescue $log << :rm"],
            [10, "Integer.prepend(Module.new { def #{op}#{ar} = ($tc = $tc.__o_add(1); super) })"],
            [10, "Integer.class_eval { alias_method :#{op}, :#{al} }"],
            [5, "Comparable.module_eval { def #{op}#{ar} = 5 }"],
          ])]
        end
      when :float
        @redef_int = @redef_float = @no_oracle = true
        # (the methods the JIT has instructions for, more often)
        op = @r.pct(40) ? @r.pick(%w[abs -@ to_i to_f == !=]) : @r.pick(FLOAT_OPS.keys)
        al = FLOAT_OPS[op]
        ar = %w[to_i abs -@ nan? floor to_f].include?(op) ? '' : '(o)'
        call = ar.empty? ? al : "#{al}(o)"
        [@r.weighted([
          [25, "Float.class_eval { def #{op}#{ar} = ($tc = $tc.__o_add(1); #{call}) }"],
          [25, "Float.class_eval { def #{op}#{ar} = #{@r.pick(%w[0 1.5 3 nil self 0.0 false])} }"],
          [10, "Float.class_eval { def #{op}#{ar} = raise(E0, \"fredef\") }"],
          [15, "Float.class_eval { undef_method :#{op} }"],
          [15, "Float.prepend(Module.new { def #{op}#{ar} = ($tc = $tc.__o_add(1); super) })"],
          [10, "Float.class_eval { alias_method :#{op}, :#{al} }"],
        ])]
      when :core
        @no_oracle = true
        [@r.pick([
          'NilClass.class_eval { def +(o) = o }',
          'NilClass.class_eval { def -(o) = 0 }',
          'NilClass.class_eval { def <(o) = true }',
          'NilClass.class_eval { def coerce(n) = [n, 1] }',
          'NilClass.class_eval { def method_missing(n, *r) = n == :nope ? super : 0 }',
          'String.class_eval { def +(o) = "S" }',
          'String.class_eval { def coerce(n) = [n, size] }',
          'Array.class_eval { def +(o) = [9] }',
          'Array.class_eval { def coerce(n) = [n, size] }',
          'Symbol.class_eval { def +(o) = 1 }',
          'TrueClass.class_eval { def +(o) = o }',
          'Object.class_eval { def coerce(n) = [n, 3] }',
          'Kernel.module_eval { def zz(x) = x }',
          'BasicObject.class_eval { def !=(o) = false }',
          'Integer.class_eval { def nil? = true }',
          'Object.class_eval { def nil? = true }',
          'Integer.class_eval { def m0(x) = self + x }',
          'Integer.class_eval { def a = 5 }',
          'Hash.class_eval { def a = 6 }',
          'Float.class_eval { def a = 7 }',
        ])]
      when :math
        f = @r.weighted(MATH)
        ar = %w[hypot atan2].include?(f) ? '(x, y)' : '(x)'
        [@r.weighted([
          [30, "def Math.#{f}#{ar} = #{@r.pick(%w[x 1.5 nil 0 x.to_f -0.0 Float::NAN :s])}"],
          [25, "Math.singleton_class.class_eval { alias_method :__m_#{f}, :#{f}; def #{f}#{ar} = ($log << :#{f} if $log.size < 40; __m_#{f}#{ar}) }"],
          [15, "Math.singleton_class.class_eval { undef_method :#{f} }"],
          [15, "Math.singleton_class.prepend(Module.new { def #{f}#{ar} = super.to_s.size })"],
          [15, "def Math.#{f}#{ar} = raise(E0, \"mredef\")"],
          # the constant names another module (the functions it has not are the old one's), and the old one again
          [14, "$mm ||= Math; Object.send(:remove_const, :Math); Object.const_set(:Math, Module.new { def self.method_missing(n, *a) = $mm.send(n, *a); def self.#{f}#{ar} = #{@r.pick(%w[x 1.5 nil x.to_f -0.0 :s])} })"],
          [6, "($mm ||= Math; Object.send(:remove_const, :Math); Object.const_set(:Math, $mm))"],
        ])]
      when :glob
        ["$g#{@r.int(@nglob)} = #{odd_value}"]
      when :gc
        ['GC.start']
      end
    end

    def emit_change
      @changes += 1
      block("unless $w#{@changes}") do
        emit("$w#{@changes} = true")
        change_code.each { |l| emit(l) }
      end
    end

    def st_change(ctx)
      return st_assign(ctx) if @changes >= @max_changes || !@r.pct(50)
      block("if #{@r.pick(ctx.counters)} == #{@r.pick([1, 2, 3, 5, 29, 30, 31, 33, 40])}") { emit_change }
    end

    # ---- definitions ----------------------------------------------------------------------
    def new_ctx(params, float, meth: true)
      c = Ctx.new([], [], [], [], [], [], false, nil, meth, false, false, [], nil, float, [], 0)
      params.each { |n, k| c[k] << n }
      c
    end

    def locals(ctx)
      @r.range(1, 3).times do |i|
        v = "t#{i}"
        emit("#{v} = #{lit(ctx)}")
        ctx.num << v
        ctx.asg << v
      end
      if @f_coll && @r.pct(35)
        emit("l0 = [#{Array.new(@r.range(0, 4)) { lit(ctx) }.join(', ')}]")
        ctx.arr << 'l0'
      end
      if @f_coll && @r.pct(20)
        emit('h0 = {}')
        ctx.hash << 'h0'
      end
      if @f_coll && @r.pct(15)
        emit('s0 = +"st"')
        ctx.str << 's0'
      end
      if @r.pct(25)
        @explosive = false
        ps = blk_params(@r.range(1, 2))
        c = ctx.fork
        c.num.concat(ps)
        e = num(c, 2)
        emit(@r.pct(60) ? "q0 = ->(#{ps.join(', ')}) { __lim(#{e}) }" : "q0 = proc { |#{ps.join(', ')}| __lim(#{e}) }")
        ctx.procs << 'q0'
      end
    end

    def gen_fn(idx)
      @cost = 0
      @mult = 1
      kinds = [[60, :num], [@f_coll ? 12 : 0, :arr], [@f_coll ? 6 : 0, :hash], [@f_coll ? 5 : 0, :str],
               [@f_obj && !@classes.empty? ? 17 : 0, :obj]]
      params = Array.new(@r.range(1, 3)) { |i| [%w[a b c][i], i == 0 ? :num : @r.weighted(kinds)] }
      style = @r.weighted([[62, :plain], [12, :rec], [14, :yielder], [12, :plain]])
      g = Fn.new("f#{idx}", params, nil, 0, 0, false, false, false, false, 0)
      extra = []
      if style != :rec
        case @r.int(10)
        when 0 then g.opt = true
                    extra << "o = #{int_lit}"
        when 1 then g.splat = true
                    extra << '*r'
        when 2 then g.kw = true
                    extra << "k: #{int_lit}"
        when 3 then g.kw = true
                    extra << '**kw'
        end
      end
      float = @f_float && @r.pct(30)
      g.float = float
      ctx = new_ctx(params, float)
      ctx.num << 'o' if g.opt
      ctx.arr << 'r' if g.splat
      ctx.num << 'k' if extra.include?("k: #{extra.last.to_s.sub('k: ', '')}") && g.kw && extra.last.start_with?('k:')
      ctx.hash << 'kw' if extra.last == '**kw'
      case style
      when :rec
        tree = @r.pct(30)
        g.rec = true
        g.maxd = tree ? 7 : 20
        @fcap = FCAP / (tree ? 64 : 21)
        params[0] = ['a', :num]
        params.unshift(['d', :num])
        ctx = new_ctx(params.drop(1), float)
        ctx.num << 'd'
        g.sig = "(#{params.map(&:first).join(', ')})"
        block("def #{g.name}#{g.sig}") do
          emit("return #{rhs(ctx, 1)} if d <= 0")
          locals(ctx)
          stmts(ctx, @r.range(0, 3))
          rest = params.drop(1).map { |n, k| k == :num && @r.pct(50) ? num(ctx, 1) : n }
          v = target(ctx)
          if tree
            emit("#{v} = __lim(#{g.name}(d - 1, #{rest.join(', ')}) #{@r.pick(%w[+ - ^])} #{g.name}(d - 2, #{rest.join(', ')}))")
          else
            emit("#{v} = __lim(#{g.name}(d - 1, #{rest.join(', ')}))")
          end
          stmts(ctx, @r.range(0, 2))
          emit(rhs(ctx, 2))
        end
        g.cost = [(@cost + 3) * (tree ? 64 : 21), FCAP].min
        @fcap = FCAP
      else
        ctx.yielder = style == :yielder
        g.sig = "(#{(params.map(&:first) + extra).join(', ')}#{style == :yielder && @r.pct(30) ? ', &blk' : ''})"
        block("def #{g.name}#{g.sig}") do
          locals(ctx)
          ctx.procs << 'blk' if g.sig.include?('&blk')
          if style == :yielder
            n = @r.pick([1, 2, 3, 5, 30, 35, 50])
            i = "i#{uid}"
            emit("#{i} = 0")
            block("while #{i} < #{n}") do
              emit("#{i} += 1")
              @mult = n
              c = ctx.fork(loop: true)
              c.num << i
              stmts(c, @r.range(0, 2))
              ya = @r.pct(12) ? "[#{num(c, 1)}, #{i}]" : "#{num(c, 1)}#{@r.pct(40) ? ", #{i}" : ''}"
              emit("#{target(ctx)} = __lim(#{target(ctx)} + yield(#{ya}))")
              @mult = 1
            end
            g.yields = n + 2
          end
          stmts(ctx, @r.range(2, 7))
          emit(rhs(ctx, 2))
        end
        g.cost = @cost + 3
      end
      @fns << g
      emit('')
    end

    def gen_class(idx)
      name = "K#{idx}"
      sup = idx > 0 && @r.pct(40) ? " < K#{@r.int(idx)}" : ''
      @classes << name
      block("class #{name}#{sup}") do
        emit(@r.pick(['attr_accessor :a, :b', 'attr_accessor :a, :b', 'attr_accessor :a, :b', 'attr_reader :a, :b', "attr_accessor :a\n  attr_reader :b"])) if sup.empty? || @r.pct(30)
        if sup.empty? || @r.pct(30)
          block('def initialize(a, b)') do
            emit('@a = a')
            emit('@b = b')
            emit("@c = #{int_lit}") if @r.pct(30)
          end
        end
        emit('def a=(v); @a = v; end') if @r.pct(20)
        %w[m0 m1].each do |m|
          next if !sup.empty? && @r.pct(40)
          @cost = 0
          @mult = 1
          ps = m == 'm0' ? [['x', :num]] : [['x', :num], ['y', :num]]
          ctx = new_ctx(ps, @f_float && @r.pct(25), meth: :k)
          ctx.num.push('@a', '@b')
          block("def #{m}(#{ps.map(&:first).join(', ')})") do
            locals(ctx)
            stmts(ctx, @r.range(0, 3))
            emit(!sup.empty? && @r.pct(40) ? "__lim(super + #{num(ctx, 1)})" : rhs(ctx, 2))
          end
          @mcost[m] = [@mcost[m], @cost + 3].max
        end
        if @r.pct(60)
          emit("def +(o) = #{name}.new(__lim(@a + (o.is_a?(K0) ? o.a : o)), @b)")
          emit("def -(o) = #{name}.new(__lim(@a - (o.is_a?(K0) ? o.a : o)), @b)") if @r.pct(50)
          emit('def <(o) = @a < (o.is_a?(K0) ? o.a : o)') if @r.pct(50)
          emit("def *(o) = #{name}.new(__lim(@a * (o.is_a?(K0) ? o.a : o)), @b)") if @r.pct(40)
          emit("def coerce(n) = [#{name}.new(n, 0), self]") if @r.pct(60)
        end
        emit('def ==(o) = o.is_a?(K0) && @a == o.a') if @r.pct(30)
        emit('def method_missing(n, *r) = n == :nope ? super : [n, r.size]') if @r.pct(25)
        emit('def respond_to_missing?(n, p = false) = n == :zz || super') if @r.pct(20)
        emit('def to_s = "' + name + '(#{__iv(@a)})"') if @r.pct(40)
        emit('def inspect = "#<' + name + ' #{__iv(@a)} #{__iv(@b)}>"')
      end
      gen_self_methods(name) if @f_self
      emit('')
    end

    # Methods that send to `self`, and that at some turn, or in the middle of one call, give
    # `self` a singleton class with another method of the name (by a hook, so that nothing
    # else is in the body); other objects of the class then run the same methods, so that
    # these are compiled for the class again before `self` goes on.
    def gen_self_methods(name)
      block("class #{name}") do
        emit("def p0(x) = #{simple_expr(%w[x x @a @b])}")
        emit("def p1(x) = #{@r.pick(['p0(x)', '__lim(p0(x))', 'p0(x + 1)', '[p0(x), @a]', 'send(:p0, x)', '(@a; p0(x))'])}")
        emit("def sl(n, k)\n    i = 0\n    r = nil\n    while i < n\n      $hook.call(self) if i == k\n      r = p1(i)\n      i += 1\n    end\n    [r, @a]\n  end")
        emit("def sb(n, k)\n    r = nil\n    #{@r.pick(['n.times', '(0...n).each', '(0...n).to_a.each', '0.upto(n - 1)'])} { |i| $hook.call(self) if i == k; r = p1(i) }\n    r\n  end")
        emit("def s1(n, k)\n    a = p1(n)\n    $hook.call(self) if k > 0\n    @a = @a\n    [a, p1(n), @a, @b]\n  end")
        emit("def sr(n, k)\n    $hook.call(self) if n == 3 && k > 0\n    return p1(0) if n <= 0\n    a = sr(n > 6 ? 5 : n - 1, k)\n    [a, p1(n)].last\n  end")
        emit("def sy(n, k)\n    a = p1(n)\n    yield self if k > 0\n    [a, p1(n)]\n  end")
        emit("def sf(n, k)\n    i = 0\n    r = nil\n    while i < n\n      Fiber.yield if i == k\n      r = p1(i)\n      i += 1\n    end\n    r\n  end")
      end
    end

    def self_driver
      k = @r.pick(@classes)
      m = @r.pick(%w[sl sb s1 sr sy sf])
      new = "#{k}.new(#{value_of(:num, true)}, #{value_of(:num, true)})"
      ch = @r.pick(['def o.p0(x) = :s0', 'def o.p1(x) = [:s1, p0(x)]', 'o.extend(MS)', 'o.singleton_class.prepend(MS)',
                    'o.define_singleton_method(:p0) { |x| x }', 'class << o; def p0(x) = @a; end',
                    'class << o; attr_reader :p2; end', 'o.instance_variable_set(:@z, 1); def o.zz = 1', 'o.singleton_class'])
      n = @r.pick([5, 35, 60, 90])
      at = @r.pick([1, 2, 29, 31, 40])
      blk = m == 'sy' ? ' { |o| $hook.call(o) }' : ''
      emit("module MS; def p0(x) = [:ms, super]; end") unless @ms
      @ms = true
      emit("$hook = proc { |o| #{ch}; w = #{new}; #{@r.pick([0, 5, 40])}.times { |z| w.p1(z); w.#{m == 'sf' ? 's1' : m}(3, -1)#{blk} } }")
      warm = m == 'sf' ? "Fiber.new { o.sf(4, 9) }.resume" : "o.#{m}(#{@r.pick([3, 40])}, #{%w[s1 sr sy].include?(m) ? 0 : -1})#{blk}"
      emit("#{@r.pick([0, 2, 35, 40])}.times { o = #{new}; #{warm} }")
      block('2.times do') do
        emit("o = #{new}")
        block('begin') do
          if m == 'sf'
            emit("f = Fiber.new { o.sf(#{n}, #{at}) }")
            emit('f.resume')
            emit('$hook.call(o)')
            emit('puts "sf #{__sh(f.alive? ? f.resume : nil)}"')
          else
            emit("puts \"#{m} \#{__sh(o.#{m}(#{n}, #{at})#{blk})}\"")
          end
          @ind -= 1
          emit('rescue => e')
          @ind += 1
          emit('puts __ex(e)')
        end
      end
      emit('')
    end

    # `st_tryyield` alone: one to three locals read only after an exception out of a `yield`
    # (or a call, or a `send`), called often enough to be compiled, by a block that raises for some
    # arguments, from the start or from some turn on.
    def try_driver
      f = "ty#{uid}"
      vs = Array.new(@r.range(1, 3)) { |i| "y#{i}" }
      val = -> { @r.pick([@r.pick(INT_SMALL), @r.pick(INT_SMALL), ':s', 'nil', 'true', '1.5', '-0.0', 'n', 'n + 1', 'n * 0.5', 'n * 1.0e300', '[n]', '"z"']) }
      op = -> { @r.pick(['yield(n)', 'yield(n)', 'yield(n)', 'yield', 'yield(n, 1)', 'w = yield(n)', '[n].each { |x| yield x }', "#{f}r(n)", "send(:#{f}r, n)"]) }
      emit("def #{f}r(n) = n % 5 == 3 ? raise(E0, 'r') : n")
      turns = @r.pick([1, 1, 3, 40])
      block("def #{f}(n)") do
        emit('r = []')
        emit('i = 0')
        block("while i < #{turns}") do
          vs.each { |v| emit("#{v} = #{val.call}") }
          emit("#{@r.pick(vs)} = #{val.call} if n.odd?") if @r.pct(40)
          block('begin') do
            emit(op.call)
            if @r.pct(50)
              emit("#{@r.pick(vs)} = #{val.call}")
              emit(op.call)
            end
            @ind -= 1
            k = @r.int(3)
            emit(k == 0 ? 'ensure' : "rescue#{@r.pick(['', ' => e', ' ArgumentError, E0'])}")
            @ind += 1
            emit("r << [#{vs.join(', ')}]")
            emit('n += 1') if @r.pct(20)
            if k == 2
              @ind -= 1
              emit('ensure')
              @ind += 1
              emit("r << #{vs[0]}")
            end
          end
          emit('i += 1')
        end
        emit('r')
      end
      emit('i = 0')
      block("while i < #{@r.pick([50, 90])}") do
        emit("$i = i")
        from = @r.pick([0, 0, 29, 31, 40])
        emit("r = (#{f}(i) { |x| raise E0, 'b' if $i >= #{from} && $i % #{@r.range(1, 5)} == 0; x } rescue [:out, $!.class])")
        emit('puts "ty #{i} #{__sh(r)}"')
        emit('i += 1')
      end
      emit('')
    end

    # A loop of nothing but an `attr_*` method, which changes at a turn (by a proc, so that
    # the loop has no other send).
    def attr_driver
      o = "$objs[#{@r.int(@nobjs)}]"
      w = @r.pct(40)
      at = @r.pick([2, 29, 31, 40, 60])
      k = "oa.class.ancestors.find { |c| c.instance_methods(false).include?(:a) }"
      emit("oa = #{o}")
      block('chg = proc do') do
        @r.pct(15) ? emit_change : emit(@r.pick(["(#{k} || K0).class_eval { def a = :new }", "(#{k} || K0).class_eval { alias_method :a, :b }",
                                                 "(#{k} || K0).class_eval { def a=(v); @a = -v; end }", "(#{k} || K0).prepend(MP)", '(def oa.a = 78)', 'oa.extend(MP)',
                                                 "K0.class_eval { def a=(v); @a = [v]; end }", '(def oa.a=(v); @a = 0; end)', 'K0.class_eval { alias_method :a, :b }']))
      end
      # (a method: in a `begin` of its own frame the send would be another op)
      al = "al#{uid}"
      block("def #{al}(o, r, chg)") do
        emit('i = 0')
        block("while i < #{@r.pick([50, 90, 120])}") do
          emit(w ? 'o.a = i' : 'r << o.a')
          emit("chg.call if i == #{at}")
          emit('i += 1')
        end
      end
      emit('r = []')
      emit("(#{al}(oa, r, chg)) rescue puts(__ex($!))")
      emit('puts __sh(r.map { |x| __iv(x) }.tally)')
      emit('puts __sh(oa.instance_variable_get(:@a))')
      emit('')
    end

    def prologue
      emit("# jitfuzz seed=#{@seed}")
      emit('$tc = 0')
      emit('$log = []')
      emit('$pr = []')
      @nglob.times { |i| emit("$g#{i} = #{int_lit}") }
      emit('class E0 < StandardError; end')
      block('def __lim(v)') do
        block('if v.is_a?(Integer)') do
          emit('(v > 1237940039285380274899124224 || v < -1237940039285380274899124224) ? v __MOD__ 1237940039285380274899124223 : v')
          @ind -= 1
          emit('elsif v.is_a?(String) || v.is_a?(Array)')
          @ind += 1
          emit('v.size > 48 ? v[0, 6] : v')
          @ind -= 1
          emit('else')
          @ind += 1
          emit('v')
        end
      end
      block('def __iv(v)') do
        emit('v.is_a?(Numeric) || v.nil? || v.is_a?(Symbol) || v == true || v == false ? v.inspect : v.class.to_s')
      end
      block('def __sh(v)') do
        emit('s = v.inspect')
        emit('s.size > 160 ? "#{s[0, 160]}..#{s.size}" : s')
      end
      emit('def __fid(a, b) = [a.equal?(b), a.class, (a.is_a?(Float) && b.is_a?(Float) ? a * 1.0 == b : a == b)]')
      # (Float#to_f is its receiver: one object, also when loops take the two as doubles)
      emit('def __ftf(x, y, n, m, k) = (i = 0; while i < n do x = x * y; i += 1; end; t = x.to_f; i = 0; while i < m do t = t * y; k = k + 1; i += 1; end; x.equal?(t))')
      emit('40.times { __ftf(1.5, 1.01, 3, 2, 0) }')
      emit('def __fret(a, k) = k ? a * 1.0 : a')
      emit('class MInc; include Math; def s(x) = sqrt(x); end')
      emit('$minc = MInc.new')
      emit('def __bt = (caller(0).select { |l| l.start_with?("t.rb:") }.map { |l| l.split(":")[1] }.uniq[1, 4] || []).join(",")')
      block('def __ex(e)') do
        emit('bt = e.backtrace')
        emit('ls = bt ? bt.select { |l| l.start_with?("t.rb:") }.map { |l| l.split(":")[1] }.uniq[0, 4].join(",") : "nil"')
        emit('ls = "" if e.is_a?(ArgumentError)')
        emit('"#{e.class}: #{e.message[0, 100]} | #{ls}"')
      end
      emit('@a = 1')
      emit('@b = 2')
      block('module MP') do
        emit('def m0(x) = ($tc += 1; super)')
        emit('def +(o) = ($tc += 2; super)')
        emit('def a = ($tc += 3; super)')
      end
      block('module MI') do
        emit('def m1(x, y) = [:mi, x]')
        emit('def zz(x) = x')
        emit('def b = :mib')
      end
      emit('')
    end

    ALIASES_AT = '#__ALIASES__'

    def aliases
      return [] unless @no_oracle
      # builtins written in Ruby on one side call the operators: CRuby is no oracle for this one
      ls = ['# jitfuzz: no-oracle']
      return ls unless @redef_int
      ls << 'class Integer'
      CONTROL_OPS.merge(FREE_OPS).each { |op, al| ls << "  alias_method :#{al}, :#{op}" }
      ls << 'end'
      if @redef_float
        ls << 'class Float'
        FLOAT_OPS.each { |op, al| ls << "  alias_method :#{al}, :#{op}" }
        ls << 'end'
      end
      ls
    end

    def driver(di)
      g = @fns[-1 - (di % @fns.size)]
      flavor = g.float ? @r.weighted([[60, :float], [40, :mixed]]) : @r.weighted([[80, :int], [@f_float ? 6 : 0, :mixed], [14, :edge]])
      m = @r.range(2, 6)
      warm = Array.new(m) do
        "[#{g.params.map { |_, k| @f_hostile && @r.pct(30) ? odd_value : value_of(k, true, flavor) }.join(', ')}]"
      end
      mix = Array.new(m) do
        odd = @f_odd && @r.pct(40) ? @r.int(g.params.size) : -1
        "[#{g.params.each_with_index.map { |(_, k), pi| pi == odd ? odd_value : value_of(k, false) }.join(', ')}]"
      end
      emit("W#{di} = [#{warm.join(', ')}]")
      emit("X#{di} = [#{mix.join(', ')}]")
      per = g.cost + (g.yields > 0 ? g.yields * 6 : 0)
      # The driver's loop is compiled itself at its 30th turn (OSR, docs/jit.md 5.11) and once
      # more when what it calls has a body: most of its turns run after that, on both kinds
      # of arguments.
      n = (DRIVER_WORK / [per, 1].max).clamp(70, 220)
      n = @r.range(70, n)
      wn = @r.pick([3, 20, 29, 30, 31, 32, 33, 35, 40, 45, 60, 64, n, n])
      idx = g.params.each_index.map { |i| "args[#{i}]" }
      idx[0] = (g.rec ? @r.range(1, g.maxd).to_s : idx[0])
      form = if g.yields > 0 then :blk
             elsif !g.rec && @r.pct(15) then :splat
             else :plain
             end
      emit('i = 0')
      emit('j = 0')
      block("while i < #{n}") do
        emit("args = i < #{wn} ? W#{di}[j] : X#{di}[j]")
        block('begin') do
          @cost = 0
          @mult = 1
          case form
          when :blk
            ps = blk_params(@r.range(1, 2))
            ctx = new_ctx([], false, meth: nil)
            ctx.num.push('i', *ps)
            ctx.asg << 'r'
            emit('r = 0')
            block("r = #{g.name}(#{idx.join(', ')}) do |#{ps.join(', ')}|") do
              blk_raise(ps)
              emit(rhs(ctx, 2))
            end
          when :splat then emit("r = #{g.name}(*args)")
          else
            extra = g.kw && @r.pct(40) ? ', k: i' : g.opt && @r.pct(40) ? ', i' : ''
            emit("r = #{g.name}(#{idx.join(', ')}#{extra})")
          end
          emit("puts \"d#{di} \#{i} \#{__sh(r)}\"")
          @ind -= 1
          emit('rescue => e')
          @ind += 1
          emit("puts \"d#{di} \#{i} \#{__ex(e)}\"")
        end
        nch = @r.weighted([[20, 0], [45, 1], [25, 2], [10, 3]])
        ks = Array.new(nch) { @r.pick([2, 5, 28, 29, 30, 31, 33, 40, 50]) }.uniq.select { |k| k < n }
        ks.each do |k|
          next if @changes >= @max_changes
          block("if i == #{k}") { emit_change }
        end
        emit('j += 1')
        emit("j = 0 if j == #{m}")
        emit('i += 1')
      end
      emit('')
    end

    def generate
      prologue
      mark = @out.size
      @max_changes = @r.weighted([[12, 0], [30, 1], [30, 2], [18, 3], [10, 5]])
      if @f_obj
        @nobjs = @r.range(2, 5)
        @r.range(1, 3).times { |i| gen_class(i) }
      end
      @r.range(2, 6).times { |i| gen_fn(i) }
      unless @classes.empty?
        objs = Array.new(@nobjs) { "#{@r.pick(@classes)}.new(#{value_of(:num, true, @r.pick(%i[int int float]))}, #{value_of(:num, true)})" }
        emit("$objs = [#{objs.join(', ')}]")
      end
      # (before the changes of the drivers, or after them)
      # (first: no body with another assumption exists then)
      @r.range(1, 2).times { attr_driver } if @f_attr
      extra = (@f_self ? Array.new(@r.range(1, 3), :self_driver) : []) +
              (@f_exc && @r.pct(25) ? Array.new(@r.range(1, 2), :try_driver) : [])
      early = @r.pct(60)
      extra.each { |d| send(d) } if early
      @r.range(1, 3).times { |di| driver(di) }
      extra.each { |d| send(d) } unless early
      emit('p $tc')
      emit('puts __sh($log)')
      @nglob.times { |i| emit("puts __sh($g#{i})") }
      emit('puts __sh($objs)') unless @classes.empty?
      emit("raise #{@r.pick(EXC)}, \"last\"") if @r.pct(3)
      @out.insert(mark, *aliases)
      # __lim must bound a value whatever the program does to Integer#%
      (@out.join("\n") + "\n").sub(/v __MOD__ (\d+)/) { @redef_int ? "v.__o_mod(#{$1})" : "v % #{$1}" }
    end
  end

  # a focused program (focus.rb) for some of the seeds; the others are what they were without it
  def self.generate(seed, opts = {}) = Focus.generate(seed) || Gen.new(seed, opts).generate
end

require_relative 'shapes_mix'
require_relative 'refine_mix'
require_relative 'args_mix'
require_relative 'kw_mix'
require_relative 'imm_mix'
require_relative 'hash_mix'
require_relative 'super_mix'
require_relative 'strings_mix'
require_relative 'regexp_mix'
require_relative 'def_mix'
require_relative 'focus'

if $PROGRAM_NAME == __FILE__
  seed = Integer(ARGV[0] || abort('usage: gen.rb SEED'))
  print JitFuzz.generate(seed)
end
