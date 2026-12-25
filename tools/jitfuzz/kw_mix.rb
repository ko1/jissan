# frozen_string_literal: true

module JitFuzz
  # `kw_mix`: hot call sites whose keywords and optional arguments are known by the code, to methods of every
  # shape of parameters (docs/keywords.md): required, optional, `*rest`, required after it, keywords with and
  # without a default, `**rest`, `**nil`, `&b`; defaults that are code (other parameters, `binding`, `raise`);
  # calls that are wrong in one or more ways; one site for several classes; `new`, `super` in both forms,
  # `send`, `define_method`, lambdas, blocks; layers that hand their arguments on (`m(...)`, `*r, **o, &b`); methods redefined with other parameters while the site is hot.
  class KwMix
    KEYS = %w[k l m n].freeze

    def self.generate(seed) = new(seed).generate

    def initialize(seed)
      @r = Random.new(seed ^ 0x5B2D1F37)
      @seed = seed
      @u = 0
    end

    def pk(*a) = a[@r.rand(a.size)]
    def pct(n) = @r.rand(100) < n

    # A default: `seen` are the variables before it.
    def default(seen)
      v = seen.empty? ? '7' : pk(*seen)
      pk('1', 'nil', ':d', '"s"', '[]', '{}', 'self.class', "(#{v}; 8)", v, "[#{v}]", '($log << :dflt; 9)', 'binding.local_variables.size', "binding.local_variable_get(:#{v == '7' ? 'zz' : v})", "(raise ArgumentError, 'dflt' if $i % 11 == 3; 4)", '(begin; raise "r"; rescue; 5; end)', '-> { $i }.call')
    end

    # [the parameters, the names of the variables]
    def params(block: false)
      ps = []
      seen = []
      add = lambda do |s, n|
        ps << s
        seen << n
      end
      @r.rand(3).times { |j| add.("a#{j}", "a#{j}") }
      @r.rand(3).times { |j| add.("o#{j} = #{default(seen)}", "o#{j}") } if pct(45)
      rest = pct(20)
      add.('*r', 'r') if rest
      add.('z', 'z') if (rest || ps.any? { it.include?('=') }) && pct(25)
      ks = KEYS.sample(pk(0, 1, 1, 2, 3, 4), random: @r)
      ks = (1..24).map { |j| "k#{j}" } + ks if pct(3)
      ks.each { |k| add.(pct(30) ? "#{k}:" : "#{k}: #{default(seen)}", k) }
      case @r.rand(12)
      when 0, 1 then add.('**kr', 'kr')
      when 2 then ps << '**nil' if ks.empty?
      when 3 then ps << '**'
      end
      add.('&b', 'b') if pct(15) && !block
      [ps.join(', '), seen, ks]
    end

    def body(seen, name)
      all = "[#{[":#{name}", *seen.map { |v| v == 'b' ? 'b&.call' : v }].join(', ')}]"
      return all if seen.empty?
      v = pk(*seen)
      w = pk(*seen)
      # (small bodies: what the JIT puts in line)
      return pk(v, "(#{v}.nil? ? #{w} : 1)", "(@s = #{v}; #{w})", "(#{v} == #{w} ? #{v} : 2)", "(#{v} ? @s : #{w})") if pct(35) && v != 'b' && w != 'b'
      pk(all, all, all, all, "(x = #{all}; #{v} = 3 unless #{v}.nil?; [x, #{v}])", "[1].map { #{all} }[0]", "(f = -> { #{v} = [#{v}]; #{all} }; f.(); f.call)", "(#{v == 'b' ? '0' : v} ? #{all} : #{all}.reverse)", "[#{all}, binding.local_variables.sort]", "[#{all}, eval('#{v == 'b' ? '1' : v}')]", "[#{all}, block_given?]", (seen.include?('kr') ? "(kr[:zz] = 1; #{all})" : all))
    end

    def sig(name, k: '')
      ps, seen, = params
      "def #{k}#{name}(#{ps}) = #{body(seen, name)}"
    end

    def value = pk('i', '1', 'nil', ':s', '[i]', '1.5', '"t"', '($log << :v; i)', 'i.to_s')

    def args
      pos = Array.new(pk(0, 0, 1, 1, 1, 2, 2, 3)) { value }
      pos[-1] = "*[#{pos[-1]}]" if pos.any? && pct(8)
      ks = KEYS.sample(pk(0, 1, 1, 1, 2, 2, 3, 4), random: @r)
      ks << 'q' if pct(7)
      kw = ks.map { |k| "#{k}: #{value}" }
      case @r.rand(24)
      when 0 then kw << '**h'
      when 1 then kw.unshift('**h')
      when 2 then kw << '**{}'
      when 3 then kw << '"str" => 1'
      when 4 then kw = ['**h']
      when 5 then kw << "#{pk(*KEYS)}: 0"
      when 6 then kw = ["**{ #{kw.join(', ')} }"]
      when 7 then pos << "{ #{kw.join(', ')} }" and kw = []
      end
      (pos + kw).join(', ')
    end

    BLOCKS = ['', '', '', '', '', ' { 6 }', ' { |x| x }', '(&nil)'].freeze

    LAYERS = [
      ['...', '%s(...)'], ['...', '%s(...)'], ['x, ...', '%s(...)'], ['x, ...', '%s(x, ...)'], ['x, ...', '%s(1, ...)'],
      ['*r, **o, &b', '%s(*r, **o, &b)'], ['*r, **o, &b', '%s(*r, **o, &b)'], ['*, **, &', '%s(*, **, &)'], ['*, **', '%s(*, **)'],
      ['*r', '%s(*r)'], ['*r', '%s(0, *r)'], ['*r', '%s(*r, 1)'], ['*', '%s(1, *)'], ['**o', '%s(**o)'], ['**o', '%s(1, **o)'], ['**', '%s(**)'], ['**', '%s(2, **, **)'],
      ['*r, k: 3, **o', '%s(*r, k: k, **o)'], ['*r, k: 3, **', '%s(*r, k:, **)'], ['*r, **o', '%s(*r, l: 1, **o)'], ['*r, **o', '%s(*r, **o, l: 1)'],
      ['*r, **o', '(x = %s(*r, **o); [x, r, o])'], ['*r, **o', '(o[:l] = 4; r << 1; x = %s(*r, **o); [x, r, o])'], ['*r, **o', '%s(*r, k: r.size, **o, &nil)'],
      ['*r, **o, &b', '[1].map { %s(*r, **o, &b) }'], ['...', '[1].map { %s(...) }'], ['*r, **o', 'send(:%s, *r, **o)'], ['...', 'public_send(:%s, ...)'],
      ['*r, **o', 'eval("%s(*r, **o)")'], ['h = {}, *r', '%s(*r, **h)'], ['*r, **o', '%s(*r, **o, &(r << 9; o[:n] = 1; nil))']
    ].freeze

    # `...` alone: every place that can read it (docs/keywords.md 6).  Not twice in one method: CRuby loses arguments of
    # the second call when the caller made the Array for the call (`f(*v, k: (1; 2))`); tests/rb has it.
    DOTS = [
      ['...', '%s(...)'], ['...', '%s(...)'], ['...', '%s(...)'], ['x, ...', '%s(x, ...)'], ['x = 6, ...', '%s(x, ...)'], ['x, y = 2, ...', '%s(y, ...)'], ['...', '%s(1, ...)'], ['...', '%s(*[4, 5], ...)'],
      ['...', 'eval("%s(...)")'], ['...', 'binding.eval("%s(...)")'], ['...', '[1].map { %s(...) }'], ['...', '-> { %s(...) }.call'], ['...', 'send(:%s, ...)'], ['...', 'method(:%s).call(...)'],
      ['...', '($i %% 7 == 3 ? GC.start : 0; %s(...))'], ['...', '(%s(...) rescue [0, m0(...)])']
    ].freeze

    # The methods f0 .. f3 of a module: each hands its arguments to m0 .. m3, some through another.
    def layers
      ms = Array.new(4) do |j|
        ps, body = pk(*(pct(40) ? DOTS : LAYERS))
        "#{pct(15) && ps.start_with?('*r') && !ps.include?('**') ? 'ruby2_keywords ' : ''}def f#{j}(#{ps}) = #{format(body, pct(20) && j > 0 ? "f#{@r.rand(j)}" : "m#{@r.rand(4)}")}"
      end
      "module Fw; #{ms.join('; ')}; end"
    end

    def call
      a = args
      b = pk(*BLOCKS)
      b = '' if b == '(&nil)'
      m = "m#{@r.rand(4)}"
      return "o.f#{@r.rand(4)}(#{a})#{b}" if pct(30)
      case @r.rand(16)
      when 0 then "o.send(#{[":#{m}", a].reject(&:empty?).join(', ')})#{b}"
      when 1 then "o.method(:#{m}).call(#{a})#{b}"
      when 2 then "o.public_send(#{[":#{m}", a].reject(&:empty?).join(', ')})"
      when 3, 4, 5 then "#{pk('P0', 'P1', 'P2')}.new(#{a})#{b}.v"
      when 6 then "L.call(#{a})"
      when 7 then "Q.call(#{a})"
      when 8 then "y(#{pk('0', 'i')}) { |#{params(block: true)[0].gsub(/binding[^,|)]*\)?/, '2')}| #{pk('1', 'i')} }"
      when 9 then "o&.#{m}(#{a})#{b}"
      when 10 then "o.gone(#{a})"
      else "o.#{m}(#{a})#{b}"
      end
    end

    def sub_method(name)
      case @r.rand(4)
      when 0
        ps, = params
        "def #{name}(#{ps}) = [:sub, super]"
      when 1
        ps, = params
        "def #{name}(#{ps}) = [:sub, super(#{args.gsub('**h', '**{ k: 1 }').gsub(/\bi\b/, '$i')})]"
      when 2 then sig(name)
      else ''
      end
    end

    def change
      pk("class A; #{sig("m#{@r.rand(4)}")}; end", "class A; #{sig("m#{@r.rand(4)}")}; end", "class B; #{sub_method("m#{@r.rand(4)}")}; end", "class P0; def initialize(#{(ps = params)[0]}) = @v = #{body(ps[1], 'p0')}; end", "class B; undef_method(:m#{@r.rand(4)}) rescue 0; end", 'class A; def self.new(*a, **k) = super; end if false', "class P1; def initialize(#{(ps = params)[0]}) = super(1, k: 2); end", 'GC.start')
    end

    # `small`: methods that the JIT puts in line, called mostly with arguments they take, given and not given in
    # every combination; the values go on in the caller's arithmetic, and a turn or two leaves the machine code.
    Sig = Struct.new(:req, :opt, :kreq, :kopt)

    def small_default(seen) = pk('1', 'nil', '2.5', ':d', 'true', *seen, *(seen.empty? ? [] : ["(#{pk(*seen)} == 1)", "@s", "(@s = #{pk(*seen)})"]))

    def small_method(name, sig)
      seen = sig.req.dup
      ps = sig.req.dup
      sig.opt.each { |v| ps << "#{v} = #{small_default(seen)}"; seen << v }
      sig.kreq.each { |v| ps << "#{v}:"; seen << v }
      sig.kopt.each { |v| ps << "#{v}: #{small_default(seen - sig.kreq + sig.kreq)}"; seen << v }
      v, w = pk(*seen, 'self'), pk(*seen, '@s')
      v = '1' if v == 'self'
      body = pk(v, v, w, "(@s = #{v}; #{w})", "(#{v} == #{w} ? #{v} : #{w})", "(#{v} ? #{w} : #{v})", (v == '1' ? w : "(#{v} = #{w == '@s' ? '7' : w}; #{v})"), "(#{w} == 1 ? #{v} : (@s ? #{w} : #{v}))", "hold(#{v}, k: #{w})")
      "def #{name}(#{ps.join(', ')}) = #{body}"
    end

    def small_args(sig)
      pos = Array.new(sig.req.size + @r.rand(sig.opt.size + 1)) { value }
      ks = (sig.kreq + sig.kopt.select { pct(50) }).shuffle(random: @r)
      case @r.rand(14)
      when 0 then pos.pop
      when 1 then ks.pop
      when 2 then ks << 'zz'
      when 3 then pos << 'i'
      end
      (pos + ks.map { |k| "#{k}: #{value}" }).join(', ')
    end

    def small
      o = ["# jitfuzz seed=#{@seed} family=kw_mix small", '$VERBOSE = nil; $log = []; $i = 0']
      sigs = Array.new(4) { Sig.new(%w[a b].first(@r.rand(3)), %w[c d].first(pk(0, 0, 1, 2)), [], []) }
      sigs.each { |s| (ks = KEYS.sample(pk(0, 1, 2, 3), random: @r)).each { |k| (pct(25) ? s.kreq : s.kopt) << k } }
      init = pk(*sigs)
      o << 'class A' << 'attr_reader :s' << "def hold(x, k: 1) = #{pk('k', 'x', '(@s = x; k)')}" << sigs.each_with_index.map { |s, j| small_method("m#{j}", s) } << small_method('initialize', init) << 'end'
      o << 'class B < A' << (pct(50) ? small_method('m0', sigs[0]) : '') << 'end'
      o << "class C; def m0(*a, **k) = [a, k]; def m1(a = 0, k: 0, l: 0) = [a, k, l]; def m2(k: 1, **o) = [k, o]; end"
      o << 'def show(x) = x.inspect.gsub(/0x\h+/, "0x")'
      o << "def try\nyield\nrescue ArgumentError, NameError, TypeError => x\n[x.class, x.message.lines.first.to_s.gsub(/0x\\h+/, '0x')[0, 110], (x.backtrace_locations || []).first(3).map { [it.lineno, it.label] }]\nend"
      ks = @r.rand(2..3).times.map do |k|
        cs = Array.new(@r.rand(1..4)) do
          j = @r.rand(4)
          pct(15) ? "#{pk('A', 'B')}.new(#{small_args(init)}).s" : "o.m#{j}(#{small_args(sigs[j])})"
        end
        o << "def w#{k}(o, i)\nt = i + 1\n#{cs.each_with_index.map { |c, j| "x#{j} = #{c}" }.join("\n")}\n#{pk('', '', 'caller_locations(0, 1)[0].lineno if i == 47', '(o.hold(i, k: t); GC.start) if i == 43')}\n[#{(0...cs.size).map { |j| "x#{j}" }.join(', ')}, t]\nend"
        k
      end
      o << "mk = -> { #{pk('A', 'A', 'B')}.new(#{small_args(init)}) }".gsub(/\bi\b/, %q($i)) << 'os = [(mk.call rescue A.allocate)' + pk('', '', ', A.allocate', ', B.allocate', ', B.allocate, C.new') + ']'
      o << 'last = {}' << 'i = 0' << "while i < #{pk(60, 90, 120)}" << '$i = i'
      at = [29, 30, 31, 33, 40, 45, 61].sample(@r.rand(0..2), random: @r)
      o << 'case i' << at.sort.map { |t| "when #{t} then #{pk("class A; #{small_method("m#{j = @r.rand(4)}", pk(*sigs))}; end", 'os[0].instance_variable_set(:@z, 1)', 'os[0].singleton_class', 'GC.start')}" } << 'end' unless at.empty?
      ks.each { |k| o << "r = show(try { w#{k}(os[i % os.size], i) }); (puts \"#{k} \#{i} \#{r}\"; last[#{k}] = r) if i < 4 || i % 10 == 9 || last[#{k}] && last[#{k}].size != r.size" }
      o << 'i += 1' << 'end' << 'puts show([$log.size, os])'
      "#{o.flatten.join("\n")}\n"
    end

    # `hand`: what a call hands on, through layers and `super`, to methods that take almost anything; the Array and the
    # Hash are the caller's variables, shown after each call: a layer or a method that changes its own must not change them.
    TAKES = ['*a, k: 0, **kr', '*a, **kr', '*a, **kr', 'a = 0, *r, k: 1, l: 2, **kr', '*a, **', '*a', 'a = 1, b = 2, *', '*a, k: 1, l: 2, m: 3, n: 4, z: 5, zz: 6', '**kr', 'a = nil, **kr', '*a, **nil', '*a, z, **kr'].freeze
    PASSED = ['k: i', 'i, k: i', 'i, z: i, k: 3', '*v', 'i, *v', '*v, i', '**h', 'i, **h', '*v, **h', '*v, **h', '*v, k: i', '*v, **h, z: i', 'k: i, **h', 'i, k: i, z: 2', 'i', '', 'h', '*v, **nil', '*v, **e', '**e', '*v, &bl', '*v, **h, &bl', '*v, **h, &(v << 8; nil)', '*v, **h, &(h[:late] = i; nil)',
              '*v, k: (v << 7; i)', '*v, **(v.pop; h)', '*v, *v, **h', 'i, *nil, **h', '*c, **c, &c'].freeze

    def hand
      o = ["# jitfuzz seed=#{@seed} family=kw_mix hand", '$VERBOSE = nil; $log = []; $i = 0', layers]
      take = lambda do |j|
        ps = pk(*TAKES)
        seen = ps.scan(/(?<![\w])(?:\*{0,2})([a-z]+)/).flatten - ['nil']
        change = [('kr[:zz] = 1' if seen.include?('kr')), ('a << 5' if ps.start_with?('*a')), ('kr.delete(:k)' if seen.include?('kr'))].compact
        all = "[:t#{j}, #{(seen + (seen.include?('kr') ? ['kr.compare_by_identity?', 'kr[:no]'] : [])).join(', ')}]"
        "def m#{j}(#{ps}) = #{pct(60) && !change.empty? ? "(#{pk(*change)}; #{all})" : all}"
      end
      o << 'class A' << 'include Fw' << 4.times.map { |j| take.(j) } << 'end'
      o << 'class B < A' << 4.times.map { |j| pct(60) ? "def m#{j}(#{pk('*r, **o', '*r, **o, &b', '*, **', '*, **, &', '...', '*r, k: 9, **o', 'x = 1, *r, **', '*r', '**o', '**')}) = #{pk('super', 'super', '[:b, super]')}".sub(/\.\.\.\) = .*/, '...) = super(...)') : '' } << 'end'
      o << 'class Cv; def to_a = ($log << :a; [1, 2]); def to_hash = ($log << :h; { z: 3 }); def to_proc = ($log << :p; -> { 4 }); end'
      o << 'def show(x) = x.inspect.gsub(/0x\h+/, "0x")'
      o << "def try\nyield\nrescue ArgumentError, NameError, TypeError => x\n[x.class, x.message.lines.first.to_s.gsub(/0x\\h+/, '0x')[0, 110], (x.backtrace_locations || []).reject { it.label =~ /#(send|public_send)\\z/ }.first(2).map { [it.lineno, it.label] }]\nend"
      ks = @r.rand(3..5).times.map do |k|
        o << "def w#{k}(o, i, v, h, e, bl, c) = o.#{pk('f', 'f', 'm')}#{@r.rand(4)}(#{pk(*PASSED)})"
        k
      end
      o << "h0 = #{pk('{ k: 5 }', '{ k: 5, z: 1 }', '{ y: 1 }', '{ k: 5, z: 1 }.compare_by_identity', 'Hash.new(3).merge(k: 1)', '{ "s" => 1, k: 2 }')}"
      o << "os = #{pk('[A.new]', '[B.new]', '[A.new, B.new]')}; last = {}; bl = -> { 6 }; c = Cv.new; e = #{pk('{}', 'Hash.new(8)', '{}.compare_by_identity')}" << 'i = 0' << "while i < #{pk(40, 60, 80)}" << '$i = i'
      ks.each do |k|
        o << 'v = [1, i]; h = h0.dup'
        o << "r = show([try { w#{k}(os[i % os.size], i, v, h, e, bl, c) }, v, h, e]); (puts \"#{k} \#{i} \#{r}\"; last[#{k}] = r) if i < 4 || i % 10 == 9 || last[#{k}] && last[#{k}].size != r.size"
      end
      o << "GC.start if i == #{pk(20, 33)}" << 'i += 1' << 'end' << 'puts show([$log.size, $log.first(9)])'
      "#{o.flatten.join("\n")}\n"
    end

    def generate
      return small if @seed / 25 % 2 == 1
      return hand if @seed / 25 % 4 == 0
      o = ["# jitfuzz seed=#{@seed} family=kw_mix", '$VERBOSE = nil; $log = []; $i = 0; zz = 0']
      o << layers << 'class A' << 'include Fw' << 4.times.map { |j| sig("m#{j}") } << 'def gone_(*) = 0' << pk('def method_missing(n, *a, **k) = [n, a, k]', 'def method_missing(n, *a, k: 0) = [n, a, k]', '') << 'end'
      o << 'class B < A' << 4.times.map { |j| sub_method("m#{j}") } << 'end'
      ps, seen, = params
      o << "class C; include Fw; #{4.times.map { |j| pct(20) ? "define_method(:m#{j}) { |#{(x = params(block: true))[0]}| #{body(x[1], "dm#{j}")} }" : sig("m#{j}") }.join('; ')}; end"
      o << "class P0; attr_reader :v; def initialize(#{ps}) = @v = #{body(seen, 'p0')}; end"
      o << "class P1 < P0; #{pk('', "def initialize(#{(x = params)[0]}) = super", "def initialize(#{(x = params)[0]}) = super(#{args.gsub('**h', '**{ k: 1 }').gsub(/\bi\b/, '$i')})")}; end"
      o << "class P2; attr_reader :v; def initialize(k:, l: 2) = (@v = [k, l]); #{pk('', '', 'def self.new(...) = super')}; end"
      x = params(block: true)
      o << "L = lambda { |#{x[0]}| #{body(x[1], 'l')} }"
      x = params(block: true)
      o << "Q = proc { |#{x[0]}| #{body(x[1], 'q')} }"
      o << "def y(i) = #{pk('yield', 'yield(i)', 'yield(i, k: 1)', 'yield(k: i, l: 2)', 'yield([i, 2], k: 1)', 'yield({ k: i })', 'yield(i, **{ m: i })')}"
      o << 'def show(x) = x.inspect.gsub(/0x\h+/, "0x")'
      o << "def try\nyield\nrescue ArgumentError, NameError, TypeError => x\nl = x.backtrace_locations || []\n[x.class, x.message.lines.first.to_s.gsub(/0x\\h+/, '0x')[0, 110], l.reject { it.label =~ /#(call|send|public_send|new|__send__|method_missing)\\z/ }.first(2).map { [it.lineno, it.label] }]\nend"
      ks = @r.rand(2..4).times.map do |k|
        cs = Array.new(@r.rand(1..3)) { call }
        o << "def w#{k}(o, i, h)\nt = i + 1\nx = #{cs.size == 1 ? cs[0] : "[#{cs.join(', ')}]"}\n[x, t]\nend"
        k
      end
      os = pk('[A.new]', '[A.new]', '[B.new]', '[A.new, B.new]', '[A.new, B.new, C.new]', '[C.new]')
      o << "os = #{os}" << 'last = {}; h = { k: 5 }' << 'i = 0' << "while i < #{pk(50, 70, 90)}" << '$i = i'
      at = [1, 5, 29, 30, 31, 33, 40, 41, 45].sample(@r.rand(0..3), random: @r)
      o << 'case i' << at.sort.map { |t| "when #{t} then try { #{change} }" } << 'end' unless at.empty?
      ks.each { |k| o << "r = show(try { w#{k}(os[i % os.size], i, h) }); (puts \"#{k} \#{i} \#{r}\"; last[#{k}] = r) if i < 4 || i % 10 == 9 || last[#{k}] && last[#{k}].size != r.size" }
      o << 'i += 1' << 'end'
      o << 'puts show([h, $log.size, $log.uniq])'
      "#{o.flatten.join("\n")}\n"
    end
  end
end
