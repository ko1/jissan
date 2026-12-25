# frozen_string_literal: true
# jitfuzz: programs of a few short pieces, each about one thing the JIT has a path for (see
# README.md, "Focused programs").  A piece is a hot loop that prints a line a turn, with
# changes of the world at some turns.  Required by gen.rb.

module JitFuzz
  class Focus
    PCT = 30
    PIECES = { construct: 16, tree: 4, literals: 8, locations: 6, dispatch: 20, yields: 9, struct: 9, receivers: 11,
               recursion: 5, branches: 9, mixins: 6, fibers: 8, hash_keys: 8, small: 22, iterate: 22 }.freeze
    TURNS = [45, 70, 90, 120].freeze
    AT = [1, 2, 4, 28, 29, 30, 31, 32, 34, 40, 41, 42].freeze

    # A class of `construct`; ivs: how many variables it may have
    Cls = Struct.new(:name, :req, :opt, :rest, :kw, :blk, :sup, :own)

    def self.generate(seed)
      r = Rng.new(seed ^ 0x5BD1E9955BD1E995)
      # (by the seed, not the weights: the other seeds' programs stay what they were)
      return new(seed, r).generate([:after_loop]) if seed % 25 == 18
      return new(seed, r).generate([:shapes]) if seed % 25 == 3
      return ShapesMix.generate(seed) if seed % 25 == 12
      return RefineMix.generate(seed) if seed % 25 == 7
      return SuperMix.generate(seed) if seed % 25 == 21
      return ArgsMix.generate(seed) if seed % 25 == 9
      return StringsMix.generate(seed) if seed % 25 == 16
      return KwMix.generate(seed) if seed % 25 == 14
      return ImmMix.generate(seed) if seed % 25 == 5
      return HashMix.generate(seed) if seed % 25 == 23
      return RegexpMix.generate(seed) if seed % 25 == 10
      return DefMix.generate(seed) if seed % 25 == 1
      r.pct(PCT) ? new(seed, r).generate : nil
    end

    def initialize(seed, rng)
      @seed = seed
      @r = rng
      @out = []
      @ind = 0
      @uid = 0
    end

    def generate(names = nil)
      names ||= Array.new(@r.range(1, 3)) { @r.weighted(PIECES.map { |k, w| [w, k] }) }
      emit("# jitfuzz seed=#{@seed} family=#{names.join(',')}")
      prologue
      names.each do |n|
        @u = (@uid += 1)
        send(n)
        emit('')
      end
      emit('puts __sh($log)')
      @out.insert(1, '# jitfuzz: no-oracle') if @no_oracle
      @out.join("\n") + "\n"
    end

    private

    def emit(s) = @out << ('  ' * @ind + s)

    def block(head, tail = 'end')
      emit(head)
      @ind += 1
      yield
      @ind -= 1
      emit(tail)
    end

    # `rescue`, `else`, `ensure` of the block being emitted
    def mid(s)
      @ind -= 1
      emit(s)
      @ind += 1
    end

    def pick(*a) = @r.pick(a)
    def pct(n) = @r.pct(n)
    def some(a, lo, hi) = Array.new(@r.range(lo, hi)) { @r.pick(a) }

    def prologue
      emit('$n = 0')
      emit('$log = []')
      emit('class E0 < StandardError; end')
      block('def __iv(v)') do
        emit('return v.inspect if v.is_a?(Numeric) || v.is_a?(String) || v.is_a?(Symbol) || v.nil? || v == true || v == false')
        emit('return "[" + v.map { |x| __iv(x) }.join(", ") + "]" if v.instance_of?(Array)')
        emit('v.class.to_s')
      end
      emit('def __st(o) = o.instance_variables.map { |v| "#{v}=#{__iv(o.instance_variable_get(v))}" }.join(" ")')
      block('def __sh(v)') do
        emit('s = __iv(v)')
        emit('s.size > 160 ? "#{s[0, 160]}..#{s.size}" : s')
      end
      block('def __ex(e)') do
        emit('m = e.message')
        emit('m = "" if m.include?("0x")')
        emit('ls = e.is_a?(ArgumentError) ? [] : e.backtrace.select { |l| l.start_with?("t.rb:") }.map { |l| l.split(":")[1] }.uniq[0, 4]')
        emit('"#{e.class}: #{m[0, 90]} | #{ls.join(",")}"')
      end
      emit('')
    end

    # a value made of the Integer in the variable v
    def val(v)
      @r.weighted([[22, v], [14, "#{v} + #{@r.range(1, 9)}"], [6, "#{v} * 3 - 1"], [8, "#{v} * 0.5"], [3, "#{v} * 1.0e300"],
                   [4, "#{v} % 3"], [6, @r.range(-2, 99).to_s], [5, pick(':s', ':t')], [4, 'nil'], [3, 'true'], [4, '1.5'],
                   [2, '-0.0'], [6, "\"s\#{#{v}}\""], [4, '"lit"'], [5, "[#{v}, 1]"], [2, '[]'], [2, "#{v} + 4611686018427387900"]])
    end

    def int(v) = @r.weighted([[30, v], [20, "#{v} + #{@r.range(1, 9)}"], [10, "#{v} * 2"], [10, @r.range(0, 99).to_s], [8, "#{v} % 5"], [5, "#{v} * 0.5"]])

    # when, among the turns
    def cond(v)
      n = @r.range(2, 7)
      @r.weighted([[60, "#{v} % #{n} == #{@r.int(n)}"], [20, "#{v} >= #{@r.pick(AT)}"], [10, "#{v}.odd?"], [10, "#{v} == #{@r.pick(AT)}"]])
    end

    # A hot loop: `body` is given the turn's variable.  changes: lines of code, each run once
    # at a turn, half the time out of a proc, so that the loop has no other op in it.
    def drive(changes: [], turns: @r.pick(TURNS))
      i = "i#{@u}"
      list = changes.sort_by { @r.int(1000) }.first(@r.weighted([[15, 0], [45, 1], [30, 2], [10, 3]]))
      ats = list.map { @r.pick(AT) }
      procs = list.map do |c|
        # (in a proc: a constant cannot be assigned in a method, where the loop may be;
        # and after some changes the others may raise)
        next nil if pct(50) && c.is_a?(String) && (list.size == 1 || pct(40) && list.none? { |l| l.to_s =~ /freeze|undef|remove|private|protected|public|alias/ })
        g = "$chg#{uid}"
        block("#{g} = proc do") do
          Array(c).each { |l| emit(l) }
          mid('rescue FrozenError, NameError => e')
          emit('puts e.class')
        end
        g
      end
      chg = lambda do
        list.each_with_index do |c, k|
          block("if #{i} == #{ats[k]}") { procs[k] ? emit("#{procs[k]}.call") : Array(c).each { |l| emit(l) } }
        end
        emit("GC.start if #{i} % #{@r.range(9, 25)} == 0") if pct(8)
      end
      late = pct(50)
      whole = lambda do
        chg.call unless late
        emit("$n = #{i}")
        yield i
        chg.call if late
      end
      case @r.int(10)
      when 0..5
        emit("#{i} = 0")
        block("while #{i} < #{turns}") do
          whole.call
          emit("#{i} += 1")
        end
      when 6 then block("#{turns}.times do |#{i}|") { whole.call }
      when 7 then block("(0...#{turns}).each do |#{i}|") { whole.call }
      when 8 then block("(0...#{turns}).to_a.each do |#{i}|") { whole.call }
      else
        m = "run#{uid}"
        block("def #{m}") do
          emit("#{i} = 0")
          block("while #{i} < #{turns}") do
            whole.call
            emit("#{i} += 1")
          end
        end
        emit(pct(30) ? "Fiber.new { #{m} }.resume" : m)
      end
    end

    def uid = (@uid += 1)

    def show(i, expr) = emit("puts \"#{@u} \#{#{i}} \#{__sh(#{expr})}\"")

    # a line a turn with the value or the exception of the code
    def shown(i, expr)
      block('begin') do
        emit("r = #{expr}")
        show(i, 'r')
        mid('rescue => e')
        emit("puts \"#{@u} \#{#{i}} \#{__ex(e)}\"")
      end
    end

    # The body of a method that evaluates `call` and returns something of it: plain, or in a
    # `begin` whose handler reads locals that nothing else reads.  v: an Integer variable.
    def site_body(call, v, again: call)
      case @r.int(10)
      when 0..3 then emit(call)
      when 4
        emit("x = #{call}")
        emit("[x, #{again}]")
      else
        vs = %w[k j l].first(@r.range(1, 3))
        vs.each { |n| emit("#{n} = #{val(v)}") }
        emit('c = 0') if (retried = pct(15))
        kind = @r.int(5)
        emit('q = []') if kind == 3
        block('begin') do
          emit('c += 1') if retried
          emit("x = #{call}")
          if pct(35)
            emit("#{@r.pick(vs)} = #{val(v)}")
            emit("x = [x, #{again}]") if pct(60)
          end
          emit("raise E0, 'own' if #{cond(v)}") if pct(15)
          case kind
          when 0
            mid('rescue => e')
            emit('retry if c < 3') if retried
            emit("return [:res, #{vs.join(', ')}, e.class]")
          when 1
            mid("rescue #{pick('E0', 'NoMethodError', 'E0, ArgumentError')}")
            emit('retry if c < 3') if retried
            emit("x = [:res, #{vs.join(', ')}]")
            mid('else')
            emit("x = [x, #{vs[0]}]")
          when 2
            mid('ensure')
            emit("$log = [#{vs.join(', ')}]")
          when 3
            mid('rescue E0')
            emit("q << #{vs[0]}")
            mid('ensure')
            emit("q << #{vs[-1]}")
          else
            mid('rescue')
            emit("x = #{vs[0]}")
          end
        end
        emit(kind == 3 ? '[x, q]' : 'x')
      end
    end

    # ---- small methods, which the JIT puts into their callers -------------------------------
    # A class of getters, predicates, setters and arithmetic of two or three levels, and a
    # caller that keeps values of its own across the calls, reads them in its handlers and
    # after them.  From a turn on the arguments, the variables or the methods are others.
    def small
      c = "S#{@u}"
      m = "m#{@u}"
      ivs = %w[@a @b @l]
      levels = Array.new(@r.range(2, 3)) { [] }
      sup = pct(20)
      emit("class #{c}0; def base(x) = #{small_expr('x', [])}; end") if sup
      block("class #{c}#{sup ? " < #{c}0" : ''}") do
        emit("attr_accessor :a, :b#{pct(50) ? ', :l' : ''}")
        block('def initialize(a)') do
          emit('@a = a')
          emit("@b = #{pct(70) ? 'a + 1' : '0.5'}")
          emit('@l = [a, 2, 3, 4.5]')
        end
        levels[0] << [:base, 1] if sup
        levels.each_with_index do |ms, lv|
          @r.range(2, 4).times do |k|
            name = "#{m}_#{lv}#{k}"
            n = @r.weighted([[25, 0], [55, 1], [20, 2]])
            small_method(name, n, ivs, lv.zero? ? [] : levels[0...lv].flatten(1))
            ms << [name.to_sym, n]
          end
        end
        block('def coerce(o)') do
          emit('$log = caller_locations(0).map { |l| [l.lineno, l.label] }.first(6)')
          emit("[#{pick('1', '2.5')}, 1]")
        end
      end
      all = levels.flatten(1)
      o = "$o#{@u}"
      emit("#{o} = #{c}.new(3)")
      # the callers
      callers = Array.new(@r.range(1, 2)) do
        f = "call#{uid}"
        t, n = @r.pick(levels.last)
        t2, n2 = @r.pick(all)
        block("def #{f}(o, x)") do
          case @r.int(6)
          when 0 then emit(small_call('o', t, n, 'x'))
          when 1..3
            vs = { 'k' => val('$n'), 'j' => 'x', 'f' => pick('0.25', '1.0e300', '3'), 's' => '"s"' }.to_a.first(@r.range(2, 4))
            vs.each { |v, e| emit("#{v} = #{e}") }
            emit("k, j = j, k") if pct(40)
            emit("f = f * 1.5") if vs.size > 2 && pct(60)
            emit("r = #{small_call('o', t, n, 'x')}")
            emit("k = #{small_call('o', t2, n2, 'x')}") if pct(50)
            emit("[r, #{vs.map(&:first).join(', ')}]")
          else site_body(small_call('o', t, n, 'x'), '$n', again: small_call('o', t2, n2, 'x'))
          end
        end
        f
      end
      # a loop that the call is in itself
      if pct(40)
        f = "call#{uid}"
        t, n = @r.pick(levels.last)
        block("def #{f}(o, x)") do
          emit('i = 0')
          emit("t = #{pick('0', '0.5', '1.0e300')}")
          emit('r = nil')
          block('while i < 5') do
            emit("r = #{small_call('o', t, n, pick('i', 'x'))}")
            emit("t += #{pick('i', '0.5', '1')}")
            emit('i += 1')
          end
          emit('[r, t, i]')
        end
        callers << f
      end
      odd = @r.weighted([[20, 'nil'], [20, '1.5'], [12, '"s"'], [12, '2**62'], [8, '4611686018427387903'], [8, '1.0e300'], [6, ':y'], [14, "#{c}.new(1)"], [6, 'true']])
      from = @r.pick(AT + [44, 50, 60])
      x = @r.weighted([[50, "(%s == #{from} ? #{odd} : %s)"], [20, "(%s >= #{from} ? #{odd} : %s)"], [20, "(%s %% #{@r.range(5, 40)} == 3 ? #{odd} : %s)"], [10, '(%s; %s)']])
      name, n = @r.pick(all)
      ps = %w[x y].first(n).join(', ')
      drive(changes: [
        "class #{c}; def #{name}(#{ps}) = #{n > 0 ? 'x' : '@b'}; end",
        "class #{c}; def #{name}(#{ps}) = [#{n > 0 ? 'x' : '@a'}, :new]; end",
        "def (#{o}).#{name}(#{ps}) = :own",
        "#{o}.instance_variable_set(:@z, 1)",
        "#{o}.instance_variable_set(:@a, #{pick('1.5', 'nil', '2**62', '"a"')})",
        "#{o}.a = #{pick('2.5', '[1]', '2**62 - 1')}",
        "#{o}.freeze",
        "#{o} = #{c}.new(1.5)",
        "#{o} = Class.new(#{c}).new(5)",
        "#{o}.b = #{c}.new(2)",
        "#{c}.prepend(Module.new { def #{name}(#{ps}) = [super] })",
        "#{c}.send(:private, :#{name})",
        "#{c}.send(:undef_method, :#{name})",
        "class #{c}; alias_method :#{name}, :#{(all.select { |a| a[1] == n } - [[name, n]]).then { |l| l.empty? ? name : @r.pick(l)[0] }}; end",
        "class #{c}; attr_reader :zz; def a = 7; end"
      ]) do |i|
        callers.each { |f| shown(i, "#{f}(#{o}, #{format(x, i, i)})") }
        emit("puts __sh($log)") if pct(20)
      end
    end

    # ---- block literals, which the JIT puts into the method they are given to ----------------
    # A class with methods that yield, and callers that give them, `times`, `each` and `map` a
    # block over a few captured variables: common ops, and at some turns something with no form
    # in line, a jump out of the block, another type, or a change of what is iterated.
    def iterate
      c = "I#{@u}"
      ys = { up: 1, sum: 1, one: 1, two: 2, none: 0, last: 1 }
      block("class #{c}") do
        emit('attr_accessor :a, :l')
        emit('def initialize(a) = (@a = a; @l = [a, 2, 3])')
        block('def up(n)') do
          emit('i = 0')
          block('while i < n') { emit('yield i'); emit('i += 1') }
          emit(pick('i', ':up', 'self.a', 'n + @a'))
        end
        block('def sum(n)') do
          emit("s = #{pick('0', '0.5', '@a')}")
          emit('i = 0')
          block('while i < n') { emit(pick('s += yield(i)', 's = yield(i) + s', 'v = yield(i); s += v if v')); emit('i += 1') }
          emit('s')
        end
        emit("def one(x) = #{pick('yield(x)', 'yield(x) + 1', '(yield x; x)', '[yield(x), x]')}")
        emit("def two(x) = #{pick('yield(x, @a)', 'yield(x, 2) + yield(@a, x)', 'yield([x, 3])')}")
        emit('def none = yield')
        block('def last(n)') do
          emit('return :none unless block_given?') if pct(60)
          emit('i = 0')
          emit('r = nil')
          block('while i < n') { emit('r = yield(i)'); emit('i += 1') }
          emit('r')
        end
      end
      # the callers may be in a module, whose constant has the name of one at the top level
      @kc = "KC#{@u}"
      emit("#{@kc} = #{pick('2', '0.5', ':top')}")
      mod = "Q#{@u}" if pct(50)
      emit("module #{mod}; extend self; #{@kc} = #{pick('7', '1.5', '"q"', '[1]')}; end") if mod
      o = "$o#{@u}"
      emit("#{o} = #{c}.new(3)")
      callers = Array.new(@r.range(1, 3)) do
        f = "call#{uid}"
        emit("module #{mod}") if mod
        block("def #{f}(o, n, x, l)") do
          emit("t = #{pick('0', '0', '1', '0.5', 'x')}")
          emit("u = #{pick('0', '1', 'n', '1.5', 'nil')}")
          emit('w = "w"') if (w = pct(40))
          emit("f = n * #{pick('0.5', '1.0e200')}") if (fl = pct(40))
          call = iterate_call('o', ys, 'n', 2)
          case @r.int(8)
          when 0..4 then emit("r = #{call}")
          when 5
            block('begin') do
              emit("r = #{call}")
              mid('rescue => e')
              emit("r = [__ex(e), t, u]")
            end
          when 6 then emit("r = catch(:c) { #{call} }")
          else
            emit('r = nil')
            emit('q = 0')
            block('while q < 4') do
              emit("r = #{call}")
              emit("t = #{pick('0', 't', 'q')}")
              emit('q += 1')
            end
          end
          emit("r = [r, #{iterate_call('o', ys, 'n', 1)}]") if pct(30)
          emit("[r, t, u#{', w' if w}#{', f' if fl}]")
        end
        emit('end') if mod
        mod ? "#{mod}.#{f}" : f
      end
      odd = @r.weighted([[20, 'nil'], [20, '1.5'], [12, '"s"'], [12, '2**62'], [8, '4611686018427387903'], [8, '1.0e300'], [6, ':y'], [6, 'true']])
      from = @r.pick(AT + [44, 50, 60])
      x = @r.weighted([[50, "(%s == #{from} ? #{odd} : 2)"], [20, "(%s >= #{from} ? #{odd} : 2)"], [20, "(%s %% #{@r.range(5, 40)} == 3 ? #{odd} : 2)"], [10, '%s']])
      l = @r.weighted([[60, "[1, %s, 3]"], [20, '(0..%s %% 9).to_a'], [10, '[]'], [10, "Array.new(%s %% 70, 1)"]])
      name = @r.pick(ys.keys)
      drive(changes: [
        "class #{c}; def #{name}(*) = :new; end",
        "class #{c}; def #{name}(*) = yield(7); end",
        "def (#{o}).#{name}(*) = (yield 1; :own)",
        "#{o}.a = #{pick('1.5', 'nil', '2**62', '"a"')}",
        "#{o}.freeze",
        "#{o} = #{c}.new(1.5)",
        "#{o} = Class.new(#{c}).new(5)",
        "#{c}.prepend(Module.new { def #{name}(*) = [super] })",
        "#{c}.send(:private, :#{name})",
        "#{c}.send(:undef_method, :#{name})",
        "class #{c}; def block_given? = false; end",
        "#{o}.l = Class.new(Array).new([1, 2])",
        "#{mod || 'Object'}.send(:remove_const, :#{@kc}); #{"#{mod}::" if mod}#{@kc} = #{pick('9', '2.5', ':new')}",
        "Object.send(:remove_const, :#{@kc})"
      ]) do |i|
        callers.each { |f| shown(i, "#{f}(#{o}, #{pick('4', '3', "#{i} % 7", '0', '1')}, #{format(x, i)}, #{format(l, i)})") }
        emit("puts __sh($log)") if pct(20)
      end
    end

    # A call with a block literal.  depth: how many literals deep it may go.
    def iterate_call(o, ys, n, depth)
      name, ar = @r.weighted([[22, ['l.each', 1]], [22, ['l.map', 1]], [18, ["#{n}.times", 1]], [6, ["#{@r.range(0, 6)}.times", 1]], [4, ['o.l.each', 1]], [40, nil]])
      unless name
        m, ar = @r.pick(ys.to_a)
        name = "#{o}.#{m}#{ar.zero? ? '' : "(#{m == :one || m == :two ? pick('x', n, '1') : n})"}"
      end
      ps = %w[i j].first(ar).map { |v| depth < 2 ? "#{v}#{depth}" : v }
      ps = [] if pct(8)
      ps = ps.first(1) if ps.size > 1 && pct(20)
      ps += ['z'] if ps.size == 1 && pct(5)
      "#{name} { #{"|#{ps.join(', ')}| " unless ps.empty?}#{iterate_body(ps.empty? ? ['t'] : ps, o, ys, depth)} }"
    end

    def iterate_body(ps, o, ys, depth)
      v = ps[0]
      b = []
      b << "t #{pick('+', '+', '-', '*')}= #{pick(v, v, '1', 'x', "#{v} * 2", 'u.to_i')}" if pct(60)
      b << "u = #{pick(v, 't', 'x', "#{ps[-1]}")}" if pct(30)
      b << "l[#{pick('0', '1', v)}] = #{pick(v, 't', '1.5', 'nil')}" if pct(6)
      b << "#{pick('l << 1 if l.size < 9', 'l.pop', 'l.clear', 'l.shift', 'l.replace([5, 6, 7, 8])', 'l.freeze', 'l = [1, 2]')} if #{v} == #{@r.range(0, 4)}" if pct(12)
      if pct(45)
        rare = @r.weighted([[10, "next #{pick('', v, 'nil')}"], [10, "break #{pick('', v, '[t]')}"], [8, 'return [:ret, t]'], [6, "raise(E0, \"r\")"], [6, 'throw(:c, t)'],
                            [8, '$log = caller_locations(0).map { |k| [k.lineno, k.label] }.first(5)'], [5, '$log = binding.local_variables.sort'], [5, 'GC.start'], [5, '$log = [__method__, block_given?]'],
                            [5, "t = [t].flatten[0]"], [4, "$pr = proc { [#{v}, t] }"], [4, "$log = [t, \"\#{u}\"]"], [4, "$log = $pr&.call"], [3, 'l.each { |g| t = g }']])
        b << "#{rare} if #{pick("#{v} == #{@r.range(0, 4)}", "#{v} == #{@r.range(1, 3)}", "$n % #{@r.range(9, 40)} == 3", "x.nil?", cond('$n'))}"
      end
      b << iterate_call(o, ys, pick('2', v == 't' ? '1' : v, '3'), depth - 1) if depth > 1 && pct(25)
      b << @r.weighted([[14, "#{v} + 1"], [10, v], [10, 't'], [8, "#{v} * x"], [6, "#{v} * 0.5"], [5, 'nil'], [5, "[#{v}, t]"], [5, "#{v} > 1"], [4, "l[#{v}]"], [4, "x + #{ps[-1]}"], [4, 'l.size'], [3, "\"\#{#{v}}\""], [3, 'o.a'], [3, "(t = #{v})"], [2, 'self.class'], [9, @kc], [5, "[#{v}, #{@kc}]"], [4, "#{v} * #{@kc}"]])
      b.join('; ')
    end

    def small_call(recv, name, n, x)
      "#{recv}.#{name}#{n.zero? ? '' : "(#{([x] + [@r.weighted([[50, x], [30, @r.range(1, 9).to_s], [10, 'nil'], [10, 'true']])]).first(n).join(', ')})"}"
    end

    # One expression of a small method: ms are the methods it may call.
    def small_expr(v, ms)
      call = lambda do
        name, n = @r.pick(ms)
        n.zero? ? name.to_s : "#{name}(#{[v, @r.pick([v, '2', '@a'])].first(n).join(', ')})"
      end
      return "#{call.call} #{pick('+', '-', '*')} #{pct(50) ? call.call : @r.pick([v, '1', '@a'])}" if !ms.empty? && pct(60)
      return call.call if !ms.empty? && pct(50)
      @r.weighted([[14, "#{v} + #{@r.range(1, 9)}"], [10, "#{v} * 2 - @a"], [8, "@a + #{v}"], [6, "#{v} * 0.5"], [5, "@a > #{v}"], [5, "#{v} == @b"],
                   [6, '@a'], [4, '@nope'], [5, "@l[#{pick(v, '1', '3')}]"], [4, '@l.size'], [3, "!#{v}"], [4, "#{v} ^ 5"], [3, "#{v} % 7"], [3, "#{v} & 6"],
                   [3, 'a + b'], [3, 'self.b'], [2, "@l << #{v}"], [2, "@l[1] = #{v}"], [2, "(@b = #{v})"], [2, "#{v} / 3"], [2, "#{v}.abs"]])
    end

    def small_method(name, n, _ivs, ms)
      ps = %w[x y].first(n)
      v = n.zero? ? '@b' : @r.pick(ps)
      head = "def #{name}#{n.zero? ? '' : "(#{ps.join(', ')})"}"
      case @r.int(8)
      when 0..3 then emit("#{head} = #{small_expr(v, ms)}")
      when 4, 5
        block(head) do
          emit("#{pick('t', '@b', '@c')} = #{small_expr(v, ms)}")
          emit(small_expr(v, ms))
        end
      when 6
        block(head) do
          block("if #{pick(v, '@a', "#{v} == 3", "#{v} > 20", '@nope')}") do
            emit(small_expr(v, ms))
            mid('else')
            emit(small_expr(v, ms))
          end
        end
      else
        # a branch that is seldom taken, with what has no form in line
        block(head) do
          emit("return #{@r.pick(["[#{v}, __method__]", 'caller_locations(0).map { |l| [l.lineno, l.label] }.first(5)', "raise(E0, \"r\")", "\"\#{@a}\"", 'binding.local_variables.sort', 'block_given?', "(@b = #{v}; [@b])"])} if #{cond(n.zero? ? '$n' : v)}")
          emit(small_expr(v, ms))
        end
      end
    end

    # ---- objects ---------------------------------------------------------------------------
    def construct
      specs = []
      @r.range(1, 3).times do |k|
        sup = k > 0 && pct(65) ? @r.pick(specs) : nil
        specs << gen_ctor_class("C#{@u}#{%w[a b c][k]}", sup)
      end
      sites = specs.sort_by { @r.int(1000) }.first(@r.range(1, 2)).map do |c|
        m = "mk#{uid}"
        # another object made in the arguments of `new`
        nested = pct(10) ? "#{@r.pick(specs).name}.allocate.class.name" : nil
        block("def #{m}(i)") { site_body(new_call(c, 'i', nested), 'i', again: new_call(c, 'i')) }
        m
      end
      one = specs.select { |c| c.req <= 1 && c.req + (c.opt || c.rest ? 1 : 0) >= 1 }
      if one.size > 1
        emit("def mp#{@u}(k, i) = k.new(i)")
        sites << [one.map(&:name)]
      end
      c = @r.pick(specs)
      drive(changes: ctor_changes(c)) do |i|
        sites.each do |m|
          block('begin') do
            if m.is_a?(Array)
              emit("o = mp#{@u}([#{m[0].join(', ')}][#{i} % #{m[0].size}], #{i})")
            else
              emit("o = #{m}(#{i})")
            end
            emit("puts \"#{@u} \#{#{i}} \#{o.is_a?(#{specs.map(&:name).join(') || o.is_a?(')}) ? o.class.to_s + \" \" + __st(o) : __sh(o)}\"")
            mid('rescue => e')
            emit("puts \"#{@u} \#{#{i}} \#{__ex(e)}\"")
          end
        end
      end
    end

    def gen_ctor_class(name, sup)
      own = sup.nil? || pct(75)
      c = own ? Cls.new(name, @r.range(0, 3), pct(25), pct(8), pct(10), pct(25), sup, true) : sup.dup.tap { |x| x.name = name; x.sup = sup; x.own = false }
      pre = "h#{name.downcase}_"
      block("class #{name}#{sup ? " < #{sup.name}" : ''}") do
        emit("def #{pre}h(x) = #{val('x')}")
        if own
          ps = ctor_params(c)
          v = c.req > 0 ? 'a' : '$n'
          block("def initialize#{ps.empty? ? '' : "(#{ps.join(', ')})"}") { ctor_body(c, v, pre) }
        end
        emit(pct(50) ? 'private def helper = @v0' : 'def helper = @v0') if pct(20)
      end
      c
    end

    def ctor_params(c)
      ps = %w[a b c].first(c.req)
      ps << "d = #{c.req > 0 ? val('a') : '7'}" if c.opt
      ps << '*rest' if c.rest
      ps << "k: #{@r.range(1, 5)}" if c.kw
      ps << '&blk' if c.blk && pct(30)
      ps
    end

    def ctor_body(c, v, pre)
      names = %w[a b c].first(c.req) + (c.opt ? ['d'] : []) + (c.rest ? ['rest'] : []) + (c.kw ? ['k'] : [])
      # as many variables as fit in an object, or more than the 16 slots made in line
      big = pct(8) ? 18 : 5
      n = 0
      set = ->(e) { emit("@v#{pct(80) ? (n += 1) % big : @r.int(big)} = #{e}") }
      sup_at = c.sup && pct(85) ? @r.int(3) : -1
      names.each { |x| set.call(x) if pct(85) }
      big.times { set.call(val(v)) } if big > 5
      @r.range(1, 5).times do |k|
        emit(super_call(c, v)) if k == sup_at
        case @r.int(20)
        when 0..5 then set.call(val(v))
        when 6..8
          block("if #{cond(v)}") { set.call(val(v)) }
        when 9
          block("if #{cond(v)}") do
            set.call(val(v))
            mid('else')
            set.call(val(v))
            set.call(val(v))
          end
        when 10, 11 then emit("raise E0, \"i\#{#{v}}\" if #{cond(v)}")
        when 12 then emit("return if #{cond(v)}")
        when 13, 14 then set.call("#{pre}h(#{v})")
        when 15 then set.call("yield(#{v})#{pct(80) ? ' if block_given?' : ''}")
        when 16 then emit("$hook.call(self) if $hook")
        when 17
          block('begin') do
            set.call("#{pre}h(#{v})")
            emit("raise E0, 'x' if #{cond(v)}")
            mid('rescue E0')
            set.call(val(v))
          end
        when 18 then emit("#{@r.range(1, 3)}.times { |t| @v#{@r.int(big)} = #{v} + t }")
        else set.call("[@v0, #{v}]")
        end
      end
      emit(super_call(c, v)) if c.sup && sup_at < 0 && pct(50)
    end

    def super_call(c, v)
      s = c.sup
      s = s.sup until s.own
      return 'super' if [s.req, s.opt, s.rest, s.kw] == [c.req, c.opt, c.rest, c.kw] && pct(80)
      n = pct(96) ? s.req + (s.opt && pct(50) ? 1 : 0) : @r.int(4)
      "super(#{Array.new(n) { |k| k == 0 ? v : val(v) }.join(', ')})#{pct(15) ? " { |z| z }" : ''}"
    end

    def new_call(c, v, nested = nil)
      n = pct(97) ? c.req + (c.opt && pct(50) ? 1 : 0) + (c.rest ? @r.int(3) : 0) : @r.int(4)
      as = Array.new(n) { |k| k == 0 ? v : (nested && k == 1 ? nested : val(v)) }
      as = ["*[#{as.join(', ')}]"] if n > 0 && pct(5)
      as << "k: #{val(v)}" if c.kw && pct(60)
      args = as.empty? ? '' : "(#{as.join(', ')})"
      recv = c.name
      form = @r.weighted([[88, '.new'], [3, '&.new'], [3, '.send(:new'], [3, '.public_send(:new'], [3, '.method(:new).call']])
      s = form.end_with?('(:new') ? "#{recv}#{form}#{as.empty? ? ')' : ", #{as.join(', ')})"}" : "#{recv}#{form}#{args}"
      c.blk && pct(60) || pct(5) ? "#{s} { |y| #{pct(12) ? "raise(E0, 'blk') if y.to_i.odd?; y" : val('y.to_i')} }" : s
    end

    def ctor_changes(c)
      n = c.name
      ps = ctor_params(c).reject { |x| x == '&blk' }.join(', ')
      v = c.req > 0 ? 'a' : '$n'
      init = "def initialize(#{ps}); @v1 = #{val(v)}; @late = #{val(v)}; end"
      [
        "#{n}.class_eval { #{init} }",
        "#{n}.class_eval { #{init} }",
        "#{n}.class_eval { def initialize(*r); @r = r.size; end }",
        "#{n}.class_eval { remove_method :initialize if method_defined?(:initialize, false) || private_method_defined?(:initialize, false) }",
        "#{n}.define_singleton_method(:new) { |*r, **kw, &b| $log = [r.size]; super(*r, **kw, &b) }",
        "def #{n}.new(*r) = [:own_new, r.size]",
        "#{n}.extend(Module.new { def new(*) = (o = super; o.instance_variable_set(:@ext, 1) if o.is_a?(Object); o) })",
        "#{n}.prepend(Module.new { def initialize(*) = (@pre = 1; super; @post = 2) })",
        "#{n}.singleton_class.send(:private, :new)",
        "#{n}.define_singleton_method(:allocate) { :never }",
        "$hook = proc { |o| $hook = nil; #{n}.class_eval { #{init} } }",
        "$hook = proc { |o| $hook = nil; def o.helper = 5; #{n}.define_singleton_method(:new) { |*r| r.size } }",
        "$hook = proc { |o| o.instance_variable_set(:@hk, o.instance_variables.size) }",
        "$hook = proc { |o| $hook = nil; raise E0, 'hook' }",
        "$hook = proc { |o| o.freeze if $n % 3 == 0 }",
        "o#{@u} = #{n}.allocate; 20.times { |t| o#{@u}.instance_variable_set(\"@w\#{t}\", t) }",
        ["Object.send(:remove_const, :#{n})", "#{n} = #{pick('Class.new { attr_reader :z; def initialize(*r) = @z = r.size }', 'Class.new { def initialize(a = 1, *r) = @q = a }', 'Class.new(StandardError)')}"],
      ]
    end

    def tree
      n = "N#{@u}"
      d = @r.range(2, 5)
      kids = pick(%w[l r], %w[l r], %w[l m r])
      block("class #{n}") do
        emit("attr_reader #{kids.map { |k| ":#{k}" }.join(', ')}")
        extra = pct(40) ? "; @d = #{kids[0]}.nil? ? 1 : [@l, 2]" : ''
        emit("def initialize(#{kids.join(', ')}); #{kids.map { |k| "@#{k} = #{k}" }.join('; ')}#{extra}; end")
        emit("def check = #{kids[0]} ? 1 + #{kids.map { |k| "#{pct(30) ? "@#{k}" : k}.check" }.join(' + ')} : 1")
      end
      emit("def #{n.downcase}t(d) = d == 0 ? #{n}.new(#{kids.map { 'nil' }.join(', ')}) : #{n}.new(#{kids.map { "#{n.downcase}t(d - 1)" }.join(', ')})")
      emit("$keep#{@u} = []")
      drive(turns: 45, changes: ["#{n}.class_eval { def check = 3 }", "#{n}.class_eval { alias_method :l, :r }",
                                 "#{n}.class_eval { def initialize(*k); @l, @r = k; @m = @r; end }", 'GC.start']) do |i|
        emit("$keep#{@u}[#{i} % 4] = #{n.downcase}t(#{i} % #{d + 1})")
        show(i, "$keep#{@u}.map(&:check)")
      end
    end

    # Arrays and Strings of every size around those made in line, thrown away or kept, changed
    # after they were made (a literal that were shared, or made too small, would show)
    def literals
      m = "lit#{@u}"
      block("def #{m}(i, keep)") do
        emit('s = 0')
        emit('f = i * 0.25')
        @r.range(2, 5).times do |k|
          x = "x#{k}"
          case @r.int(6)
          when 0..2
            emit("#{x} = [#{Array.new(@r.pick([0, 1, 2, 3, 7, 8, 9, 12])) { pct(15) ? 'f + 0.5' : val('i') }.join(', ')}]")
          when 3 then emit("#{x} = [[i, #{val('i')}], [], \"q\"]")
          when 4 then emit("#{x} = +#{('ruby lit ' * 5)[0, @r.pick([0, 1, 7, 8, 9, 16, 23, 24, 25, 40])].inspect}")
          else emit("#{x} = \"a\#{i}\#{#{val('i')}}\"")
          end
          some([1, 2, 3], 0, 1).each { emit("#{x} << #{pick('"x"', '"yy" * 12')} #{pct(50) ? "if #{cond('i')}" : ''}".rstrip) }
          emit("#{x}[0] = #{pick('"z"', '"zz"')} if #{x}.size > 0 && #{cond('i')}") if pct(40)
          emit("#{pct(50) ? "keep[i % #{@r.range(2, 6)}] = #{x}" : "s += #{x}.size"}#{pct(30) ? " if #{cond('i')}" : ''}")
          emit("s += [i, #{x}, 2][#{pick('0', '2', '-1')}]") if pct(30)
          emit("a, b = #{pick("#{x}.size, s", 's, i', "[i, #{x}.size]")}; s += a - b") if pct(25)
        end
        emit(pick('s', '[s, keep.size]', '[s, x0]', '[x1, x0, s]'))
      end
      emit("$k#{@u} = []")
      drive(changes: ['GC.start', "$k#{@u}.clear", 'class Array; def frozen_probe = 1; end', "$k#{@u}.each { |x| x.freeze }"].reject { |c| c.start_with?('class') }) do |i|
        shown(i, "#{m}(#{i}, $k#{@u})")
      end
      emit("puts __sh($k#{@u})")
    end

    def locations
      n = "L#{@u}"
      q = @r.pick(['caller_locations(0, 2).map(&:label)', 'caller_locations(0, 2).map(&:label)', 'caller_locations(0, 3).map(&:label)',
                   'caller_locations(1, 2).map(&:lineno)', 'caller_locations(0, 2).map { |l| [l.label, l.lineno] }', 'caller_locations(0, 2).map(&:base_label)'])
      block("class #{n}") do
        emit('attr_reader :w')
        emit("def initialize(i = 0, &b)\n    @w = i % #{@r.range(2, 9)} == 0 ? #{q} : i\n    b.call(self) if b\n  end")
        emit("def m(i) = #{q}")
        emit("def y(i) = yield(i)")
      end
      forms = some(["#{n}.new(i).w", "#{n}.new(i) { }.w", "#{n}.send(:new, i).w", "#{n}.public_send(:new, i).w", "[i].map { |z| #{n}.new(z).w }",
                    "#{n}.method(:new).call(i).w", "#{n}.new(*[i]).w", "$l#{@u}.m(i)", "$l#{@u}.send(:m, i)", "$l#{@u}.y(i) { |z| $l#{@u}.m(z) }",
                    "[i].each { |z| $log = $l#{@u}.m(z) }.size", "$l#{@u}.y(i) { |z| #{q} }", '1.times { |z| $log = caller_locations(0, 2).map(&:label) }',
                    "$l#{@u}.__send__(:y, i) { |z| $l#{@u}.m(z) }"], 1, 3)
      ms = forms.map { |f| "loc#{uid}".tap { |m| block("def #{m}(i)") { emit(f) } } }
      emit("$l#{@u} = #{n}.new")
      drive(changes: ["def #{n}.new(*r, &b) = super", "#{n}.class_eval { def m(i) = caller_locations(0, 1).map(&:label) }",
                      ["module #{n}P; def m(i) = super; end", "#{n}.prepend(#{n}P)"]]) do |i|
        ms.each { |m| shown(i, "#{m}(#{i})") }
      end
    end

    # ---- sends -----------------------------------------------------------------------------
    def dispatch
      n = "D#{@u}"
      ms = Array.new(@r.range(2, 6)) { |k| "m#{k}" }
      classes = ["#{n}a"] + (pct(45) ? ["#{n}b"] : []) + (pct(20) ? ["#{n}c"] : [])
      classes.each_with_index do |c, k|
        block("class #{c}#{k > 0 ? " < #{@r.pick(classes.first(k))}" : ''}") do
          (k == 0 ? ms : ms.select { pct(40) }).each { |m| send_target(m, ms) }
          if k == 0
            emit('attr_accessor :at') if pct(30)
            emit("def method_missing(n, *r) = n == :gone ? [:mm, r.size] : super") if pct(35)
            emit("def respond_to_missing?(n, p = false) = n == :gone") if pct(20)
          end
          emit(pick('def send(m, *r) = [:own, m]', 'alias_method :send, :public_send')) if k > 0 && pct(10)
          dispatch_sites(ms) if k == 0
        end
      end
      names = ms.map { |m| ":#{m}" } + some(["\"#{ms[0]}\"", ':gone', ':gone', ':class', ':nope', ':==', ':at', ':itself'], 0, 2)
      names = names.sort_by { @r.int(1000) }
      emit("NAMES#{@u} = [#{names.join(', ')}]")
      emit("TABLE#{@u} = {#{names.each_with_index.map { |x, k| "#{k} => #{x}" }.join(', ')}}")
      emit("$os#{@u} = [#{classes.map { |c| "#{c}.new" }.join(', ')}]")
      warm = @r.pick([0, 0, 5, 31, 40])
      name = pick("NAMES#{@u}[%s %% #{names.size}]", "TABLE#{@u}[%s %% #{names.size}]", "NAMES#{@u}.fetch(%s %% #{names.size})")
      m0 = ms[0]
      # `self` of a running method gets a singleton class, and others of its class run the method again
      emit('$hook = nil')
      hook = "$hook = proc { |o| $hook = nil; o.define_singleton_method(:#{@r.pick(ms)}) { |x| [:hs, x] }; 40.times { |t| #{n}a.new.go(:#{ms[-1]}, t) rescue 0 } }"
      chg = [
        hook, hook, "#{n}a.class_eval { undef_method :#{m0} }", "#{n}a.class_eval { remove_method :#{m0} }", "#{n}a.class_eval { def #{m0}(x) = [:new, x] }",
        "#{n}a.class_eval { alias_method :#{ms[1]}, :#{m0} }", "#{n}a.send(:private, :#{m0})", "#{n}a.send(:public, :#{ms[1]})", "#{n}a.send(:protected, :#{m0})",
        "#{n}a.class_eval { define_method(:#{m0}) { |x| [:dm, x] } }", "#{n}a.class_eval { def send(m, *r) = [:mine, m, r.size] }",
        "#{n}a.class_eval { def __send__(m, *r) = [:mine2, m, r.size] }", "#{n}a.class_eval { alias_method :send, :public_send }",
        "#{n}a.class_eval { def method_missing(n, *r) = [:mm2, n] }", "$os#{@u}[0].define_singleton_method(:#{m0}) { |x| [:sing, x] }",
        "$os#{@u}[0].singleton_class.class_eval { def #{ms[1]}(x) = super }", "#{n}a.prepend(Module.new { def #{m0}(x) = [:pre, super] })",
        "$os#{@u} << #{n}a.new << Class.new(#{n}a) { def #{m0}(x) = -x }.new", "NAMES#{@u}.rotate!", "TABLE#{@u}[0] = :#{ms[-1]}"
      ]
      drive(changes: chg) do |i|
        nm = format(name, i)
        nm = "#{i} < #{warm} ? :#{@r.pick(ms)} : #{nm}" if warm > 0
        emit("nm = #{nm}")
        emit("o = $os#{@u}[#{i} % $os#{@u}.size]")
        shown(i, "o.go(nm, #{i})")
        shown(i, "go#{@u}(o, nm, #{i})") if @outer
      end
    end

    def send_target(m, ms)
      vis = @r.weighted([[80, ''], [12, 'private '], [8, 'protected ']])
      others = ms.first(ms.index(m))
      case @r.int(31)
      when 24..28 then emit("#{vis}def #{m}(x) = #{cond('x')} ? raise(E0, \"#{m}\") : #{val('x')}")
      when 29 then emit("#{vis}def #{m}(x) = ($hook&.call(self); x)")
      when 0..4 then emit("#{vis}def #{m}(x) = #{val('x')}")
      when 5..8 then emit("#{vis}def #{m}(x) = #{cond('x')} ? raise(E0, \"#{m}\") : #{val('x')}")
      when 9 then emit("#{vis}def #{m}(x) = @v = #{val('x')}")
      when 10 then emit("#{vis}def #{m}(x) = [@v, @w = x]")
      when 11 then emit("#{vis}def #{m}(x, y = #{val('x')}) = [x, y]")
      when 12 then emit("#{vis}def #{m}(*r) = r")
      when 13 then emit("#{vis}def #{m}(x) = ([x].each { |y| return y + 1 }; :no)")
      when 14 then emit("define_method(:#{m}) { |x| #{val('x')} }")
      when 15, 16 then emit("#{vis}def #{m}(x) = #{others.empty? ? '[x, x]' : "send(:#{@r.pick(others)}, x)"}")
      when 17 then emit("#{vis}def #{m}(x) = #{others.empty? ? 'x.to_s' : "[#{@r.pick(others)}(x), x]"}")
      when 18 then emit("#{vis}def #{m}(x) = block_given? ? [yield(x), 1] : x")
      when 19
        # more registers than machine code calls; its locals start nil
        k = @r.pick([6, 12, 20])
        emit("#{vis}def #{m}(x)")
        emit("  #{(0...k).map { |j| "l#{j} = #{pct(50) ? 'nil' : 'x'} if #{pick('x < 0', 'x.odd?', 'false')}" }.join('; ')}")
        emit("  [#{(0...k).map { |j| "l#{j}" }.join(', ')}].compact.size")
        emit('end')
      when 20 then emit("#{vis}def #{m}(x) = binding.local_variable_get(:x)")
      when 21 then emit("#{vis}def #{m} = 3")
      when 22 then emit("#{vis}def #{m}(x) = catch(:c) { throw :c, x if x.odd?; -1 }")
      else emit("#{vis}def #{m}(x, k: 2) = [x, k]")
      end
    end

    def send_expr(recv)
      dot = recv.empty? ? '' : "#{recv}."
      @r.weighted([[30, "#{dot}send(m, i)"], [18, "#{dot}__send__(m, i)"], [16, "#{recv.empty? ? 'self.' : dot}public_send(m, i)"],
                   [8, "#{dot}send(*[m, i])"], [6, "#{dot}send(m, i) { |z| #{val('z')} }"], [1, "#{dot}send(m, i, 2)"], [1, "#{dot}send(m)"],
                   [3, "#{dot}__send__(m, *[i])"], [2, "[i].map { |z| #{dot}send(m, z) }"], [2, "#{dot.empty? ? 'self.' : dot}method(m).call(i)"]])
    end

    def dispatch_sites(ms)
      block('def go(m, i)') { site_body(send_expr(''), 'i', again: send_expr('')) }
      return unless (@outer = pct(50))
      # (in the class's text, but a method of Object: called with a receiver)
      emit("::Object.class_eval do")
      @ind += 1
      block("def go#{@u}(o, m, i)") { site_body(send_expr('o'), 'i', again: send_expr('o')) }
      @ind -= 1
      emit('end')
    end

    # A `yield` (or the call of a block) whose block raises, breaks, goes on; the blocks change
    def yields
      y = "y#{@u}"
      form = @r.pick(['yield(i)', 'yield(i)', 'yield(i)', 'yield(i, 1)', 'yield', '[i].each { |z| yield z }', "#{y}b(i) { |z| yield z }", 'yield([i, 2])', '(yield(i); yield(i + 1))'])
      emit("def #{y}b(n) = yield(n)")
      if (cls = pct(40))
        emit("class Y#{@u}; def initialize = @v = 1; def p1(x) = [@v, x]")
        @ind += 1
      end
      block("def #{y}(i)") do
        emit('a = p1(i)') if cls
        site_body(form, 'i')
        emit('[a, p1(i)]') if cls && pct(50)
      end
      if cls
        @ind -= 1
        emit('end')
        emit("$y#{@u} = Y#{@u}.new")
      end
      emit("$m#{@u} = #{@r.int(3)}")
      emit("$t#{@u} = 0")
      recv = cls ? "$y#{@u}." : ''
      blocks = Array.new(@r.range(1, 3)) do
        c = cond('x')
        @r.pick(["|x| raise E0, 'b' if x && #{c}; #{val('x.to_i')}", "|x| raise E0, 'b' if $m#{@u} == 0 && x && #{c}; x", "|x, w| $t#{@u} += 1; x ? [x, w] : raise(E0, 'nil')",
                 "|x| break :brk if x && #{c}; x", "|x| next if x && #{c}; $t#{@u} += x.to_i; x", "|x| raise(ArgumentError, 'a') if x && #{c}; [x].each { |q| $t#{@u} += q.to_i }",
                 "|(x, w)| raise E0, 'p' if $m#{@u} == 1; [w, x]"]).sub(/x && (x [%=>])/, 'x.is_a?(Integer) && \1').sub('x && x.odd?', 'x.is_a?(Integer) && x.odd?')
      end
      chg = ["$m#{@u} = 0", "$m#{@u} = 1", "$m#{@u} = 2", "def #{y}b(n) = [yield(n)]"]
      chg += ["def ($y#{@u}).p1(x) = :sing", "$y#{@u} = Y#{@u}.new", "Y#{@u}.class_eval { def p1(x) = :redef }",
              "$m#{@u} = proc { |o| $m#{@u} = 2; def o.p1(x) = :self; 40.times { |t| Y#{@u}.new.#{y}(t) { |x| 1 } } }"] if cls
      drive(changes: chg) do |i|
        blocks.each { |b| shown(i, "#{recv}#{y}(#{i}) { #{b} }") }
        shown(i, "#{recv}#{y}(#{i}) { |x| $m#{@u}.is_a?(Proc) ? ($m#{@u}.call($y#{@u}); x) : x }") if cls
      end
      emit("p $t#{@u}")
    end

    # One call site whose receivers are of more and more classes
    def receivers
      n = "R#{@u}"
      cnt = @r.range(2, 6)
      attr = pct(30)
      cs = Array.new(cnt) do |k|
        c = "#{n}#{('a'.ord + k).chr}"
        sup = k > 0 && pct(35) ? " < #{n}#{('a'.ord + @r.int(k)).chr}" : ''
        body = if attr
                 pick('attr_accessor :v', 'attr_accessor :v', 'attr_reader :v; def v=(x); @v = [x]; end', 'def v = 7; attr_writer :v', 'def v = @v; def v=(x); @w = @v = x; end',
                      'def method_missing(m, *r) = [m, r.size]')
               else
                 pick("def v(x) = #{val('x')}", "def v(x) = #{val('x')}", "def v(x) = [#{k}, x]", "def v(x) = @k = x", "def v(x, y = #{k}) = [x, y]",
                      "define_method(:v) { |x| [x, #{k}] }", 'def method_missing(m, *r) = [m, r.size]', 'private def v(x) = x', 'def w(x) = -x; alias_method :v, :w',
                      "def v(x) = #{cond('x')} ? raise(E0, 'v') : x", 'def v(*r) = r', sup.empty? ? "def v(x) = #{k}" : 'def v(x) = [:up, super]')
               end
        emit("class #{c}#{sup}; #{pct(30) ? "def initialize; #{Array.new(@r.range(1, 4)) { |j| "@z#{j} = #{j}" }.join('; ')}; end; " : ''}#{body}; end")
        pct(15) && sup.empty? && k > 0 ? "#{c}.new.tap { |o| o.define_singleton_method(:v) { |*r| [:sing, *r] } }" : "#{c}.new"
      end
      cs << @r.pick(['3', '"st"', 'nil', '2.5', '[1]', ':v']) if pct(15)
      block("def at#{@u}(o, i)") do
        if attr
          site_body(pick('(o.v = i)', '(o.v = i; o.v)', 'o.v', '[o.v, (o.v = i)]', '(o.v = o.v.to_s.size + i)'), 'i')
        else
          site_body(pick('o.v(i)', 'o.v(i)', 'o&.v(i)', 'o.v(*[i])', '[o.v(i), i]', 'o.v(i).to_s.size'), 'i')
        end
      end
      warm = @r.range(1, cs.size)
      emit("$p#{@u} = [#{cs.first(warm).join(', ')}]")
      add = cs.drop(warm).map { |c| "$p#{@u} << #{c}" }
      c = "#{n}#{('a'.ord + @r.int(cnt)).chr}"
      sig = attr ? '' : '(x)'
      drive(changes: add * 2 + ["#{c}.class_eval { def v#{sig} = :redef }", "#{c}.class_eval { def v#{sig} = :redef }",
                                "$p#{@u}[0].instance_eval { def v#{sig} = :one } unless $p#{@u}[0].is_a?(Numeric)", "#{c}.prepend(Module.new { def v#{sig} = [:pre, super] })",
                                "#{c}.class_eval { undef_method :v } if #{c}.method_defined?(:v)", "$p#{@u}.reverse!", "$p#{@u} << #{c}.new.freeze",
                                "Object.class_eval { def v(*r) = [:obj, r.size] }"]) do |i|
        shown(i, "at#{@u}($p#{@u}[#{i} % $p#{@u}.size], #{i})")
      end
      emit("puts __sh($p#{@u}.map { |o| __st(o) })") if attr
    end

    def struct
      n = "S#{@u}"
      ms = %w[a b c d].first(@r.range(1, 4))
      kw = pct(10)
      f = ms[0]
      # garuby reads a member through a redefined reader where CRuby does not (found/interp_struct_reader.rb)
      over = pct(40)
      @no_oracle ||= over
      extra = some(["def sum = [#{ms.join(', ')}]", "def #{f}2 = self[:#{f}]", "def #{ms[-1]} = [:o, super]", "def bump(i) = (self.#{f} = i)",
                    "def swap = (self[0], self[-1] = self[-1], self[0])", "def initialize(*) = (super; self[0] ||= 9)"], 0, 2).uniq
      extra.reject! { |x| x.include?('super; self') } if kw
      extra.reject! { |x| x.include?(':o, super') } unless over
      body = extra.empty? ? '' : " do\n#{extra.map { |x| "  #{x}\n" }.join}end"
      emit("#{n} = Struct.new(#{ms.map { |m| ":#{m}" }.join(', ')}#{kw ? ', keyword_init: true' : ''})#{body}")
      emit("class #{n}s < #{n}; def #{f} = [super, 1]; end") if (sub = over && pct(50))
      mk = lambda do
        c = sub && pct(40) ? "#{n}s" : n
        kw ? "#{c}.new(#{ms.map { |m| "#{m}: #{val('i')}" }.join(', ')})" : "#{c}.new(#{ms.map { val('i') }.first(pct(90) ? 4 : @r.int(5)).join(', ')})"
      end
      key = -> { pick(":#{@r.pick(ms)}", ":#{@r.pick(ms)}", "\"#{@r.pick(ms)}\"", @r.int(ms.size).to_s, '-1', pct(20) ? '9' : '0', pct(20) ? ':zz' : ":#{f}") }
      ops = lambda do
        m = @r.pick(ms)
        @r.pick(["r << o.#{m}", "r << o.#{m}", "o.#{m} = #{val('i')}", "o.#{m} = #{val('i')}", "o[#{key.()}] = #{val('i')}", "r << o[#{key.()}]", 'r << (o == q)',
                 'r << (o == o.dup)', 'r << o.to_a', "x, y = *o; r << x << y", 'r << o.eql?(q)', 'r << o.size', 'q = o.dup', "o.#{m}, q.#{m} = q.#{m}, o.#{m}",
                 'o.each { |v| r << v }', 'r << o.values_at(0)', 'case o; in [x, *] then r << x; end', "case o; in {#{m}:} then r << #{m}; end", 'r << o.members.size',
                 "r << (#{mk.()} == #{mk.()})", 'r << {o => 1}[o]', "o.#{m} = [o.#{m}].size", *extra.grep(/def (sum|bump|swap)/).map { |x| x[/sum|swap/] ? "r << o.#{x[/sum|swap/]}" : 'o.bump(i)' }])
      end
      block("def st#{@u}(o, i)") do
        emit('r = []')
        emit("q = #{mk.()}")
        @r.range(3, 7).times do
          l = ops.call
          pct(20) && l !~ /\Aq =/ ? emit("#{l} if #{cond('i')}") : emit(l)
        end
        emit('r')
      end
      i = 0
      emit("$s#{@u} = [#{mk.().gsub(/\bi\b/, i.to_s)}, #{mk.().gsub(/\bi\b/, '1')}]")
      chg = ["$s#{@u}[0].freeze", "#{n}.class_eval { def ==(o) = :eq }", "$s#{@u}[1] = Struct.new(:#{f}, :zz).new(1, 2)", "$s#{@u}[1] = $s#{@u}[0].dup", over ? "#{n}.class_eval { def to_a = [:own] }" : 'GC.start']
      chg += ["#{n}.class_eval { def #{f} = :redef }", "#{n}.class_eval { def #{f}=(v); $log = [v]; end }",
              "def ($s#{@u}[1]).#{ms[-1]} = :sing", "#{n}.class_eval { alias_method :#{f}, :#{ms[-1]} }"] if over
      drive(changes: chg) do |t|
        shown(t, "st#{@u}($s#{@u}[#{t} % 2], #{t})")
      end
    end

    # ---- control ---------------------------------------------------------------------------
    def recursion
      n = "rec#{@u}"
      ls = @r.range(0, 5)
      locals = (0...ls).map { |k| "v#{k} = #{pick("n + #{k}", 'n * 0.5', '[n]', 'nil', ':s')}" }.join('; ')
      sum = ls > 0 ? "[#{(0...ls).map { |k| "v#{k}" }.join(', ')}].size - #{ls}" : '0'
      kind = @r.pick(%i[plain plain mutual send yield each new ensure times rest])
      deep = %i[plain mutual send ensure rest].include?(kind) ? @r.range(1000, 3000) : @r.range(1000, 1800)
      base = pick('return 0 if n == 0', 'return $b.call if n == 0 && $b; return 0 if n == 0')
      emit('$b = nil')
      block("class Q#{@u}") do
        emit('def y1 = yield')
        block("def #{n}(n)") do
          emit(base)
          emit(locals) if ls > 0
          case kind
          when :plain then emit("x = #{n}(n - 1)")
          when :mutual then emit("x = #{n}b(n - 1)")
          when :send then emit("x = #{pick('send', '__send__')}(:#{n}, n - 1)")
          when :yield then emit("x = y1 { #{n}(n - 1) }")
          when :each then emit("x = 0; [n - 1].each { |m| x = #{n}(m) }")
          when :times then emit("x = 0; 1.times { x = #{n}(n - 1) }")
          when :new then emit("x = QN#{@u}.new(self, n - 1).x")
          when :ensure then emit("begin; x = #{n}(n - 1); ensure; $e = n; end")
          when :rest then emit("x = #{n}(*[n - 1])")
          end
          emit("x + 1 + #{sum}")
        end
        emit("def #{n}b(n) = n == 0 ? #{n}(0) : #{n}(n - 1) + 1") if kind == :mutual
        emit("def inf(n) = #{pick('inf(n + 1)', '[inf(n + 1)]', 'send(:inf, n + 1)', '[n].each { |x| inf(x + 1) }', 'y1 { inf(n + 1) }', "Q#{@u}.new.inf(n + 1)", '1 + inf(n + 1)')}")
        block('def over(k)') do
          emit("t = #{val('k')}")
          block('begin') do
            emit(pick('inf(0)', 'inf(k)', '[k].each { |x| inf(x) }'))
            mid('rescue SystemStackError => e')
            emit('return [e.class.to_s, t, k]')
          end
        end
      end
      emit("class QN#{@u}; attr_reader :x; def initialize(o, n) = @x = o.#{n}(n); end") if kind == :new
      emit("q = Q#{@u}.new")
      emit("#{@r.pick([0, 5, 40])}.times { |k| q.#{n}(k) }")
      sse = @r.range(1, 3)
      @r.range(2, 4).times do |k|
        shown(k, "q.#{n}(#{@r.range(deep / 2, deep)})")
        shown(k, 'q.over(3)') if k < sse
        shown(k, 'Fiber.new { [q.over(4), q.' + n + '(30)] }.resume') if pct(30)
        emit("$b = #{pick('nil', 'proc { raise E0, "deep" }', "proc { Q#{@u}.class_eval { def #{n}(n) = -1 }; 5 }", 'proc { GC.start; 7 }')}") if pct(50)
      end
    end

    WHENS = ['0', '1', '2..5', '6...9', '(10..)', ':a', ':b, :c', 'Integer', 'String', 'Symbol', 'Float', 'nil', '"str"', 'Array', '3, 4', '1.5', 'true',
             'Comparable', '->(z) { z == 7 }', '*[8, 9]', '..-1'].freeze

    def branches
      own = "W#{@u}"
      emit("class #{own}; attr_accessor :a, :n; def initialize(n) = @n = n; def ===(o) = o == @n || o == :a; def ==(o) = o.is_a?(Integer) && o == @n; end")
      emit("V#{@u} = [#{Array.new(@r.range(3, 9)) { @r.pick(['0', '1', '3', '7', '8', '12', '-4', ':a', ':b', ':zz', '"str"', '1.5', '2.0', 'nil', 'true', '[1]', "#{own}.new(3)", '2**64']) }.join(', ')}]")
      block("def br#{@u}(i, o)") do
        emit('a, b, c = 0, i, nil')
        emit('h = {}')
        emit('j = 0')
        block("while j < #{@r.pick([4, 7, 35])}") do
          emit('j += 1')
          emit("x = V#{@u}[(i + j) % V#{@u}.size]")
          if pct(80)
            v = pct(50) ? 'y = ' : ''
            emit("#{v}case x")
            some(WHENS + ["O#{@u}", own], 2, 5).uniq.each do |w|
              emit("when #{w}")
              emit("  #{v.empty? ? pick('a += 1', 'b = j', 'c ||= x', 'next if j.odd?', 'break if j > 5', 'a, b = b, a', "a = #{val('j')}; a = a.to_s.size") : pick('j', ':hit', 'b', '(next if j == 2; 4)', 'nil', val('j'))}")
            end
            emit(v.empty? ? "else\n#{'  ' * @ind}  b = j" : "else\n#{'  ' * @ind}  :none") if pct(70)
            emit('end')
            emit('c = y') unless v.empty?
          end
          some(['c ||= j', 'c &&= [c.to_s.size, j].max', 'a += 1 if c && x', 'h[x.to_s] ||= j', 'h[:k] = (h[:k] || 0) + 1', 'a, b = b, a', 'a, (b, *c) = j, [i, a, 3]',
                'a, b = x', '*a, b = i, j, 3; a = a.size', 'o.a ||= j', 'o.a &&= nil', 'o.a += 1 if o.a', '$n ||= 1', 'a = b = j', 'b, h[:m] = j, b',
                'c = x || a', 'c = (x and b)', 'a = (x ? j : i) unless x.nil?', '@z ||= i', 'c = !x'], 1, 4).each { |s| emit(s) }
          emit('a = 0 unless a.is_a?(Integer)')
        end
        emit('[a, b, c, h.size, o.a, x]')
      end
      emit("O#{@u} = #{own}.new(#{pick('1', '7', '0')})")
      drive(changes: ["#{own}.class_eval { def ===(o) = true }", "def O#{@u}.===(o) = o == 8", "V#{@u}.rotate!", "V#{@u}.map! { |x| x.is_a?(Integer) ? x + 1 : x }",
                      "#{own}.define_singleton_method(:===) { |o| o == 1 }", "O#{@u}.freeze", "class Symbol; def ===(o) = o == 3; end", "#{own}.class_eval { def a = nil }"]
                     .map { |c| c.start_with?('class Symbol') ? 'Symbol.class_eval { def ===(o) = equal?(o) || o == 3 }' : c }) do |i|
        shown(i, "br#{@u}(#{i}, O#{@u})")
      end
    end

    # What a loop leaves in locals (mostly literals) and only the code after it reads: a method
    # of one to three loops of few turns, so that the loops are compiled before the method, with an
    # op that sees another type at some calls; registers are shared with what came before.
    def after_loop
      names = %w[p q s t]
      lit = -> { pick('7', '0', '-3', 'nil', 'true', 'false', ':k', '1.5', '2.0', '9', '4611686018427387903') }
      block("def al#{@u}(n, a#{pick('', ', *r', ', o = 5', ', o = n, *r')})") do
        emit('g = 0')
        emit(pick('case n', 'case [n, a]', 'case a'))
        emit("when #{pick('Integer', 'Numeric', 'Array', 'Object')} then g = #{pick('1', 'n', 'a')}")
        emit('end')
        names.each { |x| emit("#{x} = #{pick(lit.call, 'n', '[n]', 'a')}") if pct(75) }
        @r.range(1, 3).times do |j|
          c = "c#{j}"
          body = lambda do
            emit("#{c} += 1")
            some(names, 1, 3).uniq.each do |x|
              emit("#{x} = #{pct(75) ? lit.call : pick(c, "#{c} * 2", 'n', 'a', "[#{c}]", *names)}#{pick('', '', '', " if #{c} == #{@r.range(1, 4)}", ' if n.odd?')}")
            end
            emit(pick('$g = $g + a', 'g = g + a', 'g = a', 'g += 1 if a', "g = a < #{c}", '$g = a * 2', "g = a.to_s.size + #{c}", "g = [a, #{c}]", '__iv(a)'))
            emit("#{pick('next', 'break')} if #{c} == #{@r.range(2, 9)}") if pct(25)
          end
          n = @r.pick([2, 3, 5, 8, 26, 33])
          emit("#{c} = 0")
          safe = pct(30)
          run = -> { pct(50) ? block("while #{c} < #{n}", &body) : block('begin', "end while #{c} < #{n}", &body) }
          if safe
            block('begin') do
              run.call
              mid(pick('rescue TypeError, NoMethodError => e', 'ensure'))
              emit("g = [g.class, #{names.join(', ')}]")
            end
          else
            run.call
          end
          x = @r.pick(names)
          emit(pick("g = #{x}", "#{x} = #{x} == 7 ? 3 : #{x}", "$log << __iv(#{x}) if $log.size < 30", "g = (#{x} % -2 rescue #{x})", '')) if pct(70)
        end
        emit("[g.class, #{names.join(', ')}]")
      end
      emit('$g = 0')
      odd = ['1.5', 'nil', '"s"', '4611686018427387903', '[1]', ':y', '2**64', "i#{@u} * 0.5"]
      at = [@r.range(1, 6), @r.pick(AT)]
      drive do |i|
        emit("a = #{i} % #{@r.range(5, 9)} == #{at[0] % 5} || #{i} > #{at[1]} && #{i} < #{at[1] + 4} ? #{@r.pick(odd)} : #{pick(i, '1', '2.5')}")
        emit("$g = 0 if #{i} % 4 == 0")
        shown(i, "al#{@u}(#{i}, a)")
      end
    end

    # What changes the shape of the object `o` (or nothing it shows: `dup`, an assignment).
    def shape_change(o)
      pick("#{o}.instance_variable_set(:@n#{@r.int(3)}, $n)", "#{o}.remove_instance_variable(:@#{pick('a', 'b', 'c')})", "#{o}.freeze", "#{o}.freeze",
           "#{o}.instance_eval { @a, @b = @b, @a }", "def #{o}.get0 = 50", "#{o}.singleton_class", "#{o}.grow($n)", "#{o}.grow($n)",
           "#{o}.dup.instance_variable_set(:@m, 1)", "#{o}.clear", "$shapes[$n % 3].freeze", "$shapes[$n % 3].grow(2)", "GC.start")
    end

    # A statement of a method of the class of `shapes`; vs: its locals that are Integers.
    def shape_stmt(depth, vs)
      iv = -> { "@#{pick('a', 'b', 'c', 'd')}" }
      n = -> { "(#{iv.call} || 0)" }
      v = @r.pick(vs)
      case @r.int(depth > 1 ? 13 : 18)
      when 0..2 then emit("#{v} += #{n.call}")
      when 3, 4 then emit("#{iv.call} = #{pick(v, '3', "#{v} + #{n.call}", 'nil')}")
      when 5 then emit("#{iv.call} #{pick('+= 1', '||= 4', '= @arr.size')}")
      when 6 then emit(pick("#{v} += @arr[#{pick('0', '1', "#{v} % 3", '9')}].to_i", "@arr[#{pick('0', '2')}] = #{v}", '@arr << 1', "#{v} += @arr.size", "@arr = #{pick('[1, 2]', '$bait || [3]')}"))
      when 7 then emit("#{v} += #{pick('get0', 'get1', "set0(#{v})", 'both', 'o.get0', 'o.both', 'o.a.to_i', "o.set0(#{v})", 'rare', 'o.rare')}")
      when 8 then emit("o.#{pick('a', 'b')} = #{pick(v, '6', 'nil')}")
      when 9 then emit("#{v} += 1 if @f #{pick('<', '>', '+')} 1.0")
      when 10, 11 then emit("$hook.call(#{pick('self', 'self', 'o')}) if $hook#{pick('', '', " && #{v}.odd?")}")
      when 12 then emit("#{v} += K#{@u}")
      when 13, 14 then block("if #{pick("#{v}.even?", "#{iv.call}", '$hook')}") { @r.range(1, 3).times { shape_stmt(depth + 1, vs) } }
      when 15 then block("#{pick('2', '3', '[1, 2]')}.#{pick('times', 'each')} do |q|".then { |t| t.start_with?('[') ? t.sub('times', 'each') : t.sub('each', 'times') }) { @r.range(1, 3).times { shape_stmt(depth + 1, vs + ['q']) } }
      when 16 then block('turns do |q|') { @r.range(1, 3).times { shape_stmt(depth + 1, vs + ['q']) } }
      else
        j = "j#{uid}"
        emit("#{j} = 0")
        block("while #{j} < #{@r.range(2, 5)}") do
          @r.range(1, 4).times { shape_stmt(depth + 1, vs) }
          emit("#{j} += 1")
        end
      end
    end

    # Methods that read and set variables of `self` and of another object, which may be the same
    # one, with what changes a shape in between at a few of the calls (a hook, an operand with
    # methods of its own): the tests of a shape that the JIT leaves out (docs/jit-opt.md 12).
    def shapes
      c = "S#{@u}"
      emit("K#{@u} = 2")
      # (mostly a hook that changes nothing: a call that never ran is no call in the machine code)
      emit("$calm = #{pick('proc { |t| }', 'proc { |t| }', 'proc { |t| }', 'nil')}")
      emit('$hook = $calm')
      emit('$bait = nil')
      block("class #{c}") do
        emit('attr_accessor :a, :b')
        block('def initialize(k)') do
          emit('@d = 1 if k == 1')
          emit('@a = k; @b = 2; @c = 3; @arr = [1, 2, 3]')
          emit("@f = #{pick('0.5', '1.5')}")
          emit('@d = 4 if k == 2')
        end
        emit('def get0 = @a.to_i')
        emit('def get1 = @c || 0')
        emit('def both = (@a || 1) + (@b || 1)')
        block('def set0(x)') { emit("@#{pick('a', 'b', 'c')} = x"); emit('x') }
        block('def rare') { emit('@b = (@b || 0) + 1'); emit('$hook.call(self) if $hook'); emit('@b || 0') }
        block('def turns') { emit('yield 1'); emit('@c = 1'); emit('yield @c || 5') }
        emit('def clear = instance_variables.each { |v| remove_instance_variable(v) if v != :@arr && v != :@f }')
        block('def grow(k)') { 7.times { |i| emit("@g#{i} = k if k > #{i}") } }
        @r.range(1, 3).times do |m|
          block("def go#{m}(o, x)") do
            emit('y = x')
            @r.range(3, 9).times { shape_stmt(0, %w[x y]) }
            emit('x + y')
          end
        end
        emit("def show = instance_variables.map { |v| \"\#{v}\" + __iv(instance_variable_get(v)) }.join(' ')")
      end
      gos = @out.reverse.take_while { |l| !l.start_with?('class') }.filter_map { |l| l[/def (go\d)/, 1] }.uniq
      block("class Bait#{@u}") do
        emit("def [](i) = ($hook&.call($cur); 1)")
        emit("def []=(i, x)")
        emit("  $hook&.call($cur)")
        emit('end')
        emit("def <<(x) = ($hook&.call($cur); self)")
        emit("def size = ($hook&.call($cur); 2)")
      end
      emit("$hooks = [#{Array.new(3) { "proc { |t| #{shape_change('t')} }" }.join(', ')}]")
      emit("$mk = -> { $shapes = [#{c}.new(0), #{c}.new(#{pick('0', '0', '1')}), #{c}.new(#{pick('0', '2')})] }")
      emit('$mk.call')
      ats = Array.new(3) { @r.pick(AT) }
      again = @r.range(3, 11)
      drive do |i|
        emit("$mk.call if #{i} % #{again} == 0")
        emit("$cur = $shapes[#{pick('0', '0', "#{i} % 2", "#{i} % 3")}]")
        emit("$hook = #{i} % #{again} == #{again - 1} || #{i} == #{ats[0]} ? $hooks[#{i} % 3] : $calm")
        emit("$bait = #{i} % #{again} == #{again - 2} || #{i} == #{ats[1]} ? Bait#{@u}.new : #{pick('nil', 'nil', "#{i} % 3 == 1 ? Bait#{@u}.new : nil")}")
        emit('$cur.instance_variable_set(:@arr, $bait) if $bait && !$cur.frozen?')
        gos.each { |g| shown(i, "$cur.#{g}($shapes[#{pick('0', '1', "#{i} % 3")}], #{i} % 5)") }
        emit("puts $cur.show if !$hook.equal?($calm) || #{i} % 7 == 0")
      end
      emit('$hook = $bait = nil')
    end

    def mixins
      c = "M#{@u}"
      block("class #{c}") do
        emit('include Comparable')
        emit('attr_reader :n')
        emit('def initialize(n) = @n = n')
        emit("def <=>(o) = #{pick('@n <=> o.n', '@n <=> o.n', '(o.is_a?(self.class) ? @n <=> o.n : nil)', '-(@n <=> o.n)')}")
        emit('def succ = self.class.new(@n + 1)') if pct(30)
      end
      block("class #{c}e") do
        emit('include Enumerable')
        emit('def initialize(n) = @n = n')
        block('def each') do
          emit("return to_enum(:each) { @n } unless block_given?") if pct(40)
          case @r.int(4)
          when 0 then emit("i = 0\n    while i < @n\n      yield #{val('i')}\n      i += 1\n    end")
          when 1 then emit('@n.times { |i| yield i }')
          when 2 then emit("i = 0\n    begin\n      yield i\n      i += 1\n    end while i < @n")
          else emit("i = 0\n    begin\n      (yield i; i += 1) while i < @n\n    ensure\n      $log = [i]\n    end")
          end
          emit('self')
        end
      end
      cmp = some(['x < y', 'x <= y', 'x > y', 'x == y', 'x >= y', 'x != y', 'x.between?(y, z)', 'x.clamp(*[y, z].minmax).n', '[x, y, z].max.n', '[x, y, z].sort.map(&:n)', '(x <=> y)', '[x, y].min.n', 'x.equal?(x)'], 2, 4)
      enu = some(['e.map { |v| [v] }.size', 'e.select { |v| v }.size', 'e.first(2)', 'e.first', 'e.include?(3)', 'e.to_a', 'e.inject { |p, q| q }', 'e.each_with_index.map { |v, k| k }',
                  'e.reject { |v| v }.size', 'e.each { |v| break v if v }', 'e.count', 'e.each_slice(2).to_a.size', 'e.find { |v| v == 2 }', 'e.any? { |v| v.nil? }', 'e.each_with_object([]) { |v, a| a << v }',
                  'e.reduce([]) { |a, v| a << v }', 'e.zip(e).size', 'e.group_by { |v| v.class.to_s }.size', 'e.take_while { |v| v }.size', 'e.each { |v| return :early if v == 4 }.class.to_s'], 2, 4)
      block("def mx#{@u}(i, x, y, z, e)") { emit("[#{(cmp + enu).join(', ')}]") }
      drive(changes: ["#{c}.class_eval { def <=>(o) = o.n <=> @n }", "#{c}.class_eval { def <(o) = :lt }", "#{c}.class_eval { def <=>(o) = nil }", "#{c}e.class_eval { def each = (yield 2; yield 3; self) }",
                      "#{c}e.class_eval { def map = [:own] }", "#{c}.class_eval { def ==(o) = true }", "#{c}e.prepend(Module.new { def each(&b) = super })"]) do |i|
        shown(i, "mx#{@u}(#{i}, #{c}.new(#{i} % 5), #{c}.new(#{i} % 3), #{c}.new(#{int(i)}.to_i), #{c}e.new(#{i} % 6))")
      end
    end

    def fibers
      n = "F#{@u}"
      block("class #{n}") do
        emit("k = #{@r.range(2, 9)}")
        emit("define_method(:dm) { |x#{pick('', ', y = 1')}| #{pick('x * k', '@v = x + k', '[x, k]', 'k += 1', 'x.odd? ? (next -1) : x', 'return x if x > 5; k')} }")
        emit("def ie(x) = instance_exec(x) { |z| #{pick('@v = z', '[@v, z]', 'dm(z)', '@w ||= z; @w', 'z.odd? ? (next 0) : z')} }")
        emit("def ct(x)\n    k = #{val('x')}\n    r = catch(:t) do\n      #{pick('[x].each { |q| throw :t, [q, k] if q.odd? }', 'th(x)', 'begin; th(x); ensure; $log = [k]; end', 'x.times { |q| throw(:t, q) if q > 3 }', 'throw :t if x % 3 == 0; k')}\n    end\n    [r, k]\n  end")
        emit("def th(x) = x % #{@r.range(2, 4)} == 0 ? throw(:t, x) : x")
        block('def gen(n)') do
          emit('i = 0')
          block('while i < n') do
            emit(pick('Fiber.yield i', 'x = Fiber.yield(i); i += 1 if x == 5', 'Fiber.yield(dm(i), i)', 'Fiber.yield(ct(i))', "begin; Fiber.yield i; raise E0, 'g' if i % 9 == 8; rescue E0; $log = [:g, i]; end", '[i].each { |z| Fiber.yield z }'))
            emit('i += 1')
          end
          emit(pick(':done', "raise(E0, 'end')", 'nil'))
        end
        emit("def en(n) = Enumerator.new { |y| i = 0; while i < n; #{pick('y << i', 'y.yield(i, 1)', 'y << i << -i', 'y << dm(i)')}; i += 1; end; :r }")
      end
      emit("$f#{@u} = #{n}.new")
      len = @r.pick([10, 35, 60, 200])
      emit("$fb#{@u} = Fiber.new { $f#{@u}.gen(#{len}) }")
      emit("$en#{@u} = #{pick("$f#{@u}.en(#{len})", "(0...#{len}).each", '[1, nil, :a, 2.5].cycle', "[3, 4, 5].each_with_index", "{a: 1, b: 2}.each")}")
      parts = some(["$fb#{@u}.resume(i % 6)", "$fb#{@u}.resume(i % 6)", "$en#{@u}.next", "$en#{@u}.next", "[$en#{@u}.peek, $en#{@u}.next]", "$f#{@u}.dm(i)", "$f#{@u}.ie(i)", "$f#{@u}.ct(i)",
                    "Fiber.new { |x| Fiber.yield(x + 1); x }.then { |f| [f.resume(i), f.resume] }", "$f#{@u}.instance_exec(i) { |z| @v = z; dm(z) }", "catch(:t) { $f#{@u}.th(i); :fell }", "$f#{@u}.instance_eval { @v }"], 2, 4)
      block("def fs#{@u}(i)") { site_body("[#{parts.join(', ')}]", 'i', again: "$f#{@u}.ct(i)") }
      drive(changes: ["#{n}.class_eval { def th(x) = throw(:t, :new) }", "#{n}.class_eval { define_method(:dm) { |x| [:dm2, x] } }", "$en#{@u}.rewind", "$fb#{@u} = Fiber.new { $f#{@u}.gen(5) }",
                      "def ($f#{@u}).dm(x) = [:sing, x]", "def ($f#{@u}).ct(x) = super"]) do |i|
        shown(i, "fs#{@u}(#{i})")
      end
    end

    def hash_keys
      h = "$h#{@u}"
      mk = @r.pick(['Hash.new(0)', 'Hash.new { |q, k| q[k] = 0 }', 'Hash.new { |q, k| k.to_s.size }', 'Hash.new { |q, k| q[k] = q.size }', '{}', "Hash.new { |q, k| raise E0, 'dflt' if q.size > 4; 1 }", "H#{@u}.new(1)"])
      # (garuby's `dig` calls a redefined `[]`, CRuby's does not: one of the two in a program)
      own = mk.start_with?('H') && !mk.start_with?('Hash') || pct(30)
      emit("class H#{@u} < Hash; def [](k) = super(k).to_i + 100; end") if mk.start_with?('H' + @u.to_s)
      keys = some(['i % 4', 'i', ':a', ':"k#{i % 3}"', '"s#{i % 3}"', '"fixed"', '[i % 2, "x"]', '[i % 3]', 'i * 0.5', 'nil', '1.0', '2**64 + i % 2', 'i % 3 == 0'], 1, 3)
      emit("#{h} = #{mk}")
      emit("#{[':a', '1', '"fixed"', 'nil'].first(@r.range(0, 4)).map { |k| "#{h}[#{k}] = 3" }.join('; ')}") if pct(50)
      block("def hs#{@u}(h, i)") do
        emit('r = []')
        @r.range(3, 7).times do
          k = @r.pick(keys)
          l = @r.pick(["h[#{k}] += 1", "h[#{k}] += 1", "h[#{k}] = i", "h[#{k}] = i", "r << h[#{k}]", "r << h[#{k}]", "r << h.delete(#{k})", "r << h.fetch(#{k}, -1)",
                       "r << h.key?(#{k})", 's = 0; h.each { |a, b| s += h[a].to_i + b.to_i }; r << s', 'r << h.size', 'r << h.keys.last', "h[#{k}] ||= i", 'h.each { |a, b| break r << b }',
                       "k = #{k}; h[k] = 1; r << h[k]", 'r << h.to_a.last', 'h.each_pair { |a, b| h[a] = b.to_i + 1 }', 'h.shift if h.size > 6', 'r << h.map { |a, b| b.to_i }.sum', 'r << h.sum { |a, b| b.to_i }',
                       "r << h.select { |a, b| b.to_i.odd? }.size", "k = +\"m\"; h[k] = i; k << \"x\"; r << h[k] << h[\"m\"]", 'h.delete_if { |a, b| b.to_i % 5 == 0 }', 'r << h.values.first', "r << (h == {1 => 3})", own ? 'r << h.size' : "r << h.dig(#{k})"])
          emit(pct(20) && !l.include?(';') ? "#{l} if #{cond('i')}" : l)
        end
        emit('h.clear if h.size > 40')
        emit('r')
      end
      drive(changes: ["#{h}.default = 5", "#{h}.default_proc = proc { |q, k| :dp }", "#{h}.freeze", (own ? "#{h}.define_singleton_method(:[]) { |k| 7 }" : 'GC.start'), "#{h} = #{h}.dup", "#{h}.clear", "#{h} = {1 => 2, 'fixed' => 9}"]) do |i|
        shown(i, "hs#{@u}(#{h}, #{i})")
      end
      emit("puts __sh(#{h}.to_a)")
    end
  end
end
