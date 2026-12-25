# frozen_string_literal: true

module JitFuzz
  # `imm_mix`: small methods that call builtins of what is no heap object (Integer, Float, Symbol, nil, true, false),
  # some on a branch only, so that they go in line in hot callers and the call is what the interpreter finishes; the
  # builtins are redefined, removed, prepended or made private while the callers are hot.
  class ImmMix
    CALLS = {
      'Integer' => ['succ', 'pred', 'to_s', 'hash == 5.hash', 'gcd(6)', 'fdiv(2)', 'digits', 'zero?', 'bit_length', 'clamp(1, 7)', 'to_a', 'size', 'between?(1, 3)', 'chr', 'eql?(3)', 'pow(2, 5)', 'nil?', 'frozen?'],
      'Float' => ['floor', 'to_i', 'nan?', 'abs', 'round', 'to_s', 'divmod(2)', 'zero?', 'nil?'],
      'Symbol' => ['size', 'length', 'to_s', 'to_proc.call("ab")', 'succ', 'empty?', '[](0)', 'upcase', 'nil?', 'inspect'],
      'NilClass' => ['to_a', 'to_s', 'nil?', 'inspect', '&(1)', 'to_h', 'size'],
      'TrueClass' => ['&(nil)', 'to_s', '^(true)', 'nil?', 'size']
    }.freeze
    VALUES = { 'Integer' => %w[i 3 -1 i%5], 'Float' => %w[1.5 -0.0 i*0.5], 'Symbol' => %w[:a :size :to_a :""], 'NilClass' => %w[nil], 'TrueClass' => %w[true] }.freeze

    def self.generate(seed) = new(seed).generate

    def initialize(seed)
      @r = Random.new(seed ^ 0x3C6EF372)
      @seed = seed
    end

    def pk(*a) = a[@r.rand(a.size)]
    def pct(n) = @r.rand(100) < n

    def redefine(c)
      m = pk(*CALLS[c])[/\A[a-z_]+\??|\A[&^]/]
      # (what the program itself needs of Integer stays)
      return 'GC.start' if m.nil? || c == 'Integer' && %w[to_s zero? succ].include?(m)
      pk("class #{c}; def #{m}(*a) = [:re, a]; end", "class #{c}; prepend(Module.new { def #{m}(*a) = [:pre, super] }); end", "class #{c}; alias old_#{m[/\w+/] || 'op'} #{m}; def #{m}(*a, k: 1) = [k, old_#{m[/\w+/] || 'op'}(*a)]; end",
         "class #{c}; private :#{m}; end", "class #{c}; undef_method(:#{m}) rescue 0; end")
    end

    def generate
      c = pk(*CALLS.keys, 'Integer', 'Symbol')
      o = ["# jitfuzz seed=#{@seed} family=imm_mix", '$VERBOSE = nil', 'class T', 'attr_accessor :s', 'def initialize = @s = 0']
      ms = Array.new(3) do |j|
        call = "x.#{pk(*CALLS[c])}"
        call = call.sub('.', '&.') if pct(8) && call =~ /\.\w/
        call = "x.send(:#{(pk(*CALLS[c])[/\A[a-z_]\w*\??/] || 'size')})" if pct(6)
        o << pk("def m#{j}(x, i) = #{call}", "def m#{j}(x, i) = i % #{pk(2, 7, 40)} == 0 ? #{call} : i", "def m#{j}(x, i) = i > #{pk(20, 33, 45)} ? #{call} : x",
                "def m#{j}(x, i, y = #{call}) = i == 9 ? y : i", "def m#{j}(x, i, k: 2) = (@s = i; i % 9 == 8 ? [k, #{call}] : k)", "def m#{j}(x, i) = (y = i + 1; z = i % 5 == 4 ? #{call} : y; [y, z][1])")
        j
      end
      o << 'end' << "def try\nyield\nrescue StandardError => x\n[x.class, x.message.gsub(/0x\\h+/, '0x')[0, 80], x.backtrace_locations.reject { it.label =~ /#(send|call|to_proc)\\z/ }.first(3).map { [it.lineno, it.label] }]\nend"
      vs = VALUES[c] + (pct(25) ? VALUES[pk(*VALUES.keys)] : [])
      2.times do |k|
        o << "def w#{k}(t, i)\nq = i * 2\nx = #{pk(*vs)}\na = t.m#{pk(*ms)}(x, i)\nb = t.m#{pk(*ms)}(#{pk(*vs, 'x')}, i)\n#{pk('', 'q += caller_locations(0, 1)[0].lineno if i == 41', 't.s = q')}\n[a, b, q, t.s]\nend"
      end
      o << 't = T.new' << 'i = 0' << "while i < #{pk(60, 90, 120)}"
      at = [5, 29, 31, 34, 41, 47, 63].sample(@r.rand(0..2), random: @r)
      o << 'case i' << at.sort.map { |n| "when #{n} then try { #{redefine(c)} }" } << 'end' unless at.empty?
      2.times { |k| o << "r = try { w#{k}(t, i) }.inspect; puts \"#{k} \#{i} \#{r}\" if i < 3 || i % 8 == 7 || i > 28 && i < 36" }
      "#{(o << 'i += 1' << 'end').flatten.join("\n")}\n"
    end
  end
end
