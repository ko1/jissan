# def_mix: methods compiled at their first call (docs/lazy-compile.md): `def` in `def`, in blocks, evals and class bodies; the
# order of the first calls; redefinition, alias, `define_method`, Method objects kept, `Module#dup`; refinements and
# `import_methods`.  (Of the review of load-1, 2026-12-25.)
module JitFuzz
  class DefMix
    def self.generate(seed) = new(seed).program

    NAMES = %w[f0 f1 f2 f3 f4 f5]
    def initialize(seed) = (@r = Random.new(seed); @seed = seed; @n = 0)
    def pick(*a) = a[@r.rand(a.size)]
    def u = (@n += 1)
    def chance(p) = @r.rand < p

    PARAMS = ["", "a", "a = 1", "a, b = a", "*r", "a = 2, *r", "a = 1, k: a", "*r, **k", "*r, &blk", "a = (return :early if [1].size == 1; 1)", "(a, b), c = 3", "...", "a = [1].map { |x| x + 1 }", "a = (def dd%d = :dd; 5)", "a = binding.local_variables.size", "*, **nil", "a = __LINE__, *r"]

    def vars(params) = params.scan(/\b([abckr])\b(?=[,) =:]|$)/).flatten.uniq - (params == "..." ? %w[a b] : [])

    def expr(depth, vs)
      v = vs.empty? ? @r.rand(9).to_s : pick(*vs, @r.rand(9).to_s)
      case @r.rand(depth > 2 ? 12 : 30)
      when 0 then v
      when 1 then "[#{v}, __method__]"
      when 2 then "__LINE__"
      when 3 then "[#{v}].map { |q#{i = u}| [q#{i}, #{v}] }"
      when 4 then "\"s\#{#{v}}\""
      when 5 then "(#{v}.tw rescue :notw)"
      when 6 then "#{v}.inspect.size"
      when 7 then "[1, 2].map { it.to_s }"
      when 8 then "/x\#{#{v}}/o.source"
      when 9 then "(1..5).select { |i| true if (i == 2)..(i == 4) }"
      when 10 then "self.class.name.to_s[0, 3]"
      when 11 then "/a#{@r.rand(3)}/.source"
      when 12, 13 then "call(self, :#{pick(*NAMES)}, #{v})"
      when 14 then "eval(#{expr(depth + 1, vs).inspect.gsub('\\e', 'e')})"
      when 15 then "eval(\"def #{pick(*NAMES)}(z = 7) = [z, :ev#{u}]; 1\")"
      when 16 then "(def #{pick(*NAMES)}(z = 1) = [:nested#{u}, z, #{expr(depth + 1, ["z"])}])"
      when 17 then "(class << self; def #{n = pick(*NAMES)} = [:sing#{u}, (super() rescue :nosup)]; end; singleton_methods.size)"
      when 18 then @pat ? "(super() rescue :ns)" : "(super rescue :ns)"
      when 19 then "(super(#{v}) rescue :ns)"
      when 20 then "binding.local_variables.sort.first(3)"
      when 21 then "binding.eval(\"[1].map { |w| [w, #{v}] }\")"
      when 22 then "(begin; raise 'e#{u}'; rescue => e; [e.message, e.backtrace_locations[0].lineno]; ensure; #{v}; end)"
      when 23 then "[3].each { |y| return [:ret, y, #{v}] if #{chance(0.3)} }"
      when 24 then "(self.class.send(:remove_method, :#{pick(*NAMES)}) rescue 0; 1)"
      when 25 then "(o = self; Class.new(o.class) { def #{pick(*NAMES)}(*x) = [:sub#{u}, (super rescue :ns)] }.new.then { |s| call(s, :#{pick(*NAMES)}, 1) })"
      when 26 then "define_singleton_method(:ds#{u}) { |c = 2| [c, #{v}] }"
      when 27 then "Fiber.new { |x| def fb#{i = u}(y) = [y, Fiber.yield(y)]; fb#{i}(x) }.then { |f| [f.resume(1), f.resume(2)] }"
      when 28 then "%w[a b].each_with_index.map { |s, i| [s, i, #{v}] }"
      else "[[1, 2], [3]].flat_map { |p, q| [p, q, _x = #{v}] }"
      end
    end

    def defn(name = pick(*NAMES), mark = u)
      pr = pick(*PARAMS)
      pr = format(pr, mark) if pr.include?("%d")
      vs = vars(pr)
      vs = [] if pr == "..."
      @pat = pr.start_with?("(") || pr == "..." || pr.include?("nil")
      pre = pick("", "", "", "private ", "public ")
      if chance(0.5)
        "#{pre}def #{name}(#{pr}) = [:m#{mark}, #{expr(0, vs)}]"
      else
        b = (0..@r.rand(3)).map { "    v#{u} = #{expr(0, vs)}" }
        "#{pre}def #{name}(#{pr})\n#{b.join("\n")}\n    [:m#{mark}, #{expr(0, vs)}#{pr == "..." ? ", (h0(...) rescue :noh)" : ""}]\n  end"
      end
    end

    def cls(i)
      kind = i == 0 ? "class K0" : pick("class K#{i} < K#{@r.rand(i)}", "module M#{i}")
      @mods << "M#{i}" if kind.start_with?("module")
      @classes << "K#{i}" if kind.start_with?("class")
      # (a module leaves a class of that name too, for the superclass of later ones)
      s = +"#{kind}\n"
      (1 + @r.rand(4)).times { s << "  #{defn}\n" }
      s << "  alias_method(:#{pick(*NAMES)}, :#{pick(*NAMES)}) rescue 0\n" if chance(0.4)
      s << "  (define_method(:#{pick(*NAMES)}, instance_method(:#{pick(*NAMES)})) rescue 0)\n" if chance(0.3)
      s << "  ruby2_keywords(def #{pick(*NAMES)}(*r) = [:rk#{u}, call(self, :#{pick(*NAMES)}, *r)])\n" if chance(0.2)
      s << "end\n"
      s << "class K#{i} < K0; end\n" if kind.start_with?("module")
      @classes << "K#{i}" if kind.start_with?("module")
      s
    end

    def world
      k = pick(*@classes)
      case @r.rand(11)
      when 0, 1 then "class #{k}; #{defn}; end"
      when 2 then "#{k}.class_eval #{defn.inspect}, 'ce#{u}.rb', #{@r.rand(50)}"
      when 3 then @mods.empty? ? "$s = 1" : "#{k}.include #{pick(*@mods)}"
      when 4 then @mods.empty? ? "$s = 2" : "#{k}.prepend #{pick(*@mods)}"
      when 5 then "(#{k}.send(:remove_method, :#{pick(*NAMES)}) rescue 0)"
      when 6 then "(#{k}.send(:undef_method, :#{pick(*NAMES)}) rescue 0)"
      when 7 then "#{k} = #{k}.dup"
      when 8 then "$kept << (#{k}.instance_method(:#{pick(*NAMES)}) rescue nil)"
      when 9 then "(#{k}.alias_method :#{pick(*NAMES)}, :#{pick(*NAMES)} rescue 0)"
      else "$kept.compact.each { |m| (o = #{k}.new; p [:kept, (call2 { m.bind(o).call })]) }"
      end
    end

    def calls
      k = pick(*@classes)
      n = pick(*NAMES)
      case @r.rand(9)
      when 0, 1 then "o = #{k}.new; p [#{u}, call(o, :#{n}, 1)]"
      when 2 then "o = #{k}.new; p [#{u}, call2 { o.#{n} }, call2 { o.#{pick(*NAMES)}(1, 2) }]"
      when 3 then "o = #{k}.new; p [#{u}, call2 { [1, 2].map(&o.method(:#{n})) }]"
      when 4 then "o = #{k}.new; #{pick(3, 40)}.times { |i| r = call2 { o.#{n}(i) }; p r if i % 13 == 0 }"
      when 5 then "p [#{u}, (#{k}.instance_method(:#{n}).then { |m| [m.arity, m.parameters, m.source_location&.last, m.name, m.original_name] } rescue :none)]"
      when 6 then "o = #{k}.new; p [#{u}, call2 { o.send(:#{n}, *[1, 2, 3].first(#{@r.rand(4)})) }, call2 { o.public_send(:#{n}, k: 5) }]"
      when 7 then "p [#{u}, (#{k}.instance_methods(false) & #{NAMES.map(&:to_sym)}).sort]"
      else "o = #{k}.new; p [#{u}, call2 { o.#{n}([1, 2]) { 3 } }]"
      end
    end

    def refinement
      n = u
      imp = @mods.empty? ? "" : "    import_methods #{pick(*@mods)}\n"
      s = +"module Rf#{n}\n  refine(#{pick("Integer", *@classes)}) do\n    def tw(z = 1) = [:tw#{n}, z, (super() rescue :ns)]\n    #{defn}\n    #{defn}\n#{imp if chance(0.6)}  end\nrescue ArgumentError, NameError => e\n  p e.class\nend\n"
      k = pick(*@classes)
      use = "class Us#{n}\n  def initialize(*) = nil\n  #{defn}\n  def go(o) = [(1.tw rescue :no), call2 { o.#{pick(*NAMES)}(1) }, call2 { o.then(&:#{pick(*NAMES)}) }]\nend\np [#{u}, Us#{n}.new.go(#{k}.new)]\n"
      s << (case @r.rand(4)
            when 0 then use + "eval(\"using Rf#{n}\\n\" + #{use.gsub("Us#{n}", "Uz#{n}").inspect})\n"
            when 1 then "$binding#{n} = binding\n$binding#{n}.eval 'using Rf#{n}'\n$binding#{n}.eval #{use.inspect}\n"
            when 2 then "eval #{("using Rf#{n}\n" + use).inspect}\n" + use.gsub("Us#{n}", "Uy#{n}")
            else "using Rf#{n}\n" + use
            end)
    end

    def program
      @classes = []
      @mods = []
      s = +"# defgen #{@seed}\n$kept = []\n$depth = 0\ndef call2\n  return :deep if ($depth += 1) > 12\n  yield\nrescue StandardError, LocalJumpError => e\n  [e.class, e.message.lines.first.to_s.gsub(/0x\\h+/, 'X')[0, 60]]\nensure\n  $depth -= 1\nend\ndef call(o, m, *a) = call2 { o.respond_to?(m, true) ? o.send(m, *a) : :none }\n"
      parts = (0..1 + @r.rand(3)).map { |i| cls(i) }
      s << parts.join
      (8 + @r.rand(10)).times do
        s << (chance(0.35) ? "#{world}\n" : chance(0.15) ? refinement : "#{calls}\n")
      end
      # each program ends with every name of every class
      @classes.uniq.each { |k| NAMES.each { |n| s << "p [:#{k}, :#{n}, call(#{k}.new, :#{n}, 4)]\n" } }
      s
    end
  end
end
