# frozen_string_literal: true

module JitFuzz
  # `regexp_mix`: hot loops of matches (docs/regexp.md): the literals (one object each), `/o`, `$~` and `$1` across calls, blocks
  # and iterations, `case`, gsub with a block that matches too, scan, StringScanner-like walks by position, and matches that
  # raise.  What a pattern matches is tools/refuzz's; here it is what machine code, collections and handlers do around it.
  class RegexpMix
    PATS = %w[/(a+)(b)?/ /(\d+)/ /(?<x>[a-z])(?<y>\d)?/ /\s*(\w+)/ /b|(c)/ /(?<=a)b/ /^(.)(.*)$/ /(é|a)/ /x*/ /([^ab]+)(.)/].freeze
    def self.generate(seed) = new(seed).generate
    def initialize(seed)
      @seed = seed
      @r = Random.new(seed)
    end
    def pk(*a) = a[@r.rand(a.size)]
    def pat
      x = @r.rand(10)
      return pk(*PATS) if x < 7
      return "/\#{k}|(b)/#{pk('', 'o', 'i')}" if x < 9
      'RE[i % RE.size]'
    end

    def stmt(d)
      case @r.rand(d > 1 ? 9 : 13)
      when 0 then "log << (s =~ #{pat}) << $1"
      when 1 then "log << $1 << $~&.begin(0) if s =~ #{pat}"
      when 2 then "log << s[#{pat}] << $&"
      when 3 then "log << #{pat}.match?(s) << $2"
      when 4 then "case s when #{pat} then log << :a << $1 when #{pat} then log << :b << $+ else log << $~ end"
      when 5 then "log << (#{pat} === s) << $`"
      when 6 then "m = #{pat}.match(s, i % 3); log << (m && m[0]) << $~.equal?(m)"
      when 7 then "log << s.sub(#{pat}, '<\\\\0>') << s.index(#{pat})"
      when 8 then "log << other(s) << $1"
      when 9 then "log << s.gsub(#{pat}) { |x| #{pk('x.size.to_s', '$1.to_s * 2', '(x =~ /a/).to_s', '$~.begin(0).to_s')} } << $1"
      when 10 then "s.scan(#{pat}) { |x| #{stmt(d + 1)}; #{pk('', 'break if log.size > 30', 'next if x == "a"')} }"
      when 11 then "#{@r.rand(1..3)}.times { |j| #{stmt(d + 1)} }\nlog << $1"
      else "begin\n#{stmt(d + 1)}\n#{pk('Regexp.new("(" + k)', 'raise "x" if i % 7 == 3', '"\xff" =~ /a/')}\nrescue => e\nlog << e.class << $1\nend"
      end
    end

    def generate
      n = @r.rand(1..3)
      defs = Array.new(n) { |k| "def m#{k}(s, i, k, log)\n#{Array.new(@r.rand(2..4)) { stmt(0) }.join("\n")}\nlog << #{pk('$~&.to_a', '$1', '$~&.pre_match')}\nend" }.join("\n")
      texts = Array.new(5) { Array.new(@r.rand(6)) { pk('a', 'b', 'c', 'aa', '12', ' ', 'é', "\\n", 'x') }.join }
      <<~RUBY
        # jitfuzz seed=#{@seed} family=regexp_mix
        $VERBOSE = nil
        RE = [/a(.)/, /(\\d)(\\d)/, /(?:(b)|c)+/]
        def other(s) = s =~ /(.)$/ ? $1 : nil
        #{defs}
        T = [#{texts.map { |t| "\"#{t}\"" }.join(', ')}]
        i = 0
        while i < #{pk(45, 90)}
          log = []
          #{Array.new(n) { |k| "m#{k}(T[i % 5]#{pk('', '.dup', ' + i.to_s')}, i, #{pk('"a"', '"[ab]"', 'i.to_s')}, log)" }.join("\n  ")}
          puts "\#{i} \#{log.inspect} \#{$~.inspect}"
          i += 1
        end
      RUBY
    end
  end
end
