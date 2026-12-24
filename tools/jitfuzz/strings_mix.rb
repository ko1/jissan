# frozen_string_literal: true

module JitFuzz
  # `strings_mix`: loops of String operations on a few variables whose Strings are of three
  # encodings, ASCII only, of several bytes a character, broken or empty (docs/encoding.md).  What
  # the header says of a String (its encoding, its coderange) goes through the fast paths of `+`,
  # `<<`, `==`, interpolation, `size` and `[]` from one operation to the next: a wrong one shows in a
  # later `size`, `valid_encoding?` or `ascii_only?`, or in whether two Strings go together; and each
  # String shown is compared with one made anew of its bytes (`STALE`).  No `lines` of a broken separator: after it
  # CRuby's own marks are wrong.
  class StringsMix
    LITS = ['"ab"', '"é"', '"aé"', '""', '"あい"', '"\xff"', '"\xe3\x81"', '"\x82"', '"a\xffb"', '"0"', '"\u{1f600}"'].freeze
    TURNS = [45, 70, 100].freeze

    def self.generate(seed) = new(seed).generate

    def initialize(seed)
      @seed = seed
      @r = Random.new(seed)
      @out = []
    end

    def pk(*a) = a[@r.rand(a.size)]
    def var = pk('a', 'b', 'c', 'd')

    def lit
      l = pk(*LITS)
      case @r.rand(6)
      when 0, 1, 2 then l
      when 3 then "#{l}.b"
      when 4 then "#{l}.dup.force_encoding(\"US-ASCII\")"
      else pk('i.to_s', 'nil.to_s', ':é.to_s', ':ab.to_s', '1.5.to_s', '[i].pack("C")', '[i + 200].pack("C")', '[233].pack("U")', 'i.chr', '(i + 180).chr')
      end
    end

    def value(d = 0)
      return pk(var, var, lit) if d > 1
      x = value(d + 1)
      case @r.rand(27)
      when 0, 1, 2 then "(#{x} + #{value(d + 1)})"
      when 3, 4 then "\"\#{#{x}}#{pk('', '-', 'é')}\#{#{value(d + 1)}}\""
      when 5 then "\"k\#{i}\#{#{x}}\""
      when 6, 7 then "#{x}[#{pk('0', '1', '0, 1', '0, 2', '1..', '-1', '-2..', '0...-1')}].to_s"
      when 8 then "#{x}.byteslice(#{pk('0', '1', '0, 2', '1..', '0..')}).to_s"
      when 9 then "#{x}.dup"
      when 10 then "#{x}.b"
      when 11 then "#{x}.dup.force_encoding(\"#{pk('UTF-8', 'US-ASCII', 'BINARY')}\")"
      when 12 then "#{x}.#{pk('reverse', 'upcase', 'succ', 'chop', 'chomp', 'squeeze', 'to_s', 'scrub', 'capitalize', 'swapcase')}"
      when 13 then "(#{x} * #{pk(0, 1, 2)})"
      when 14 then "[#{x}, #{value(d + 1)}].join#{pk('', '("-")', '("é")')}"
      when 15 then "#{x}.sub(#{pk('"a"', '/a/', '/./', '"é"')}, #{value(d + 1)})"
      when 16 then "#{x}.gsub(#{pk('"a"', '/a/', '//')}) { #{value(d + 1)} }"
      when 17 then "#{x}.tr(#{pk('"a"', '"^a"', '"é"')}, #{pk('"b"', '"é"', '""')})"
      when 18 then "#{x}.ljust(#{pk(3, 6)}, #{pk('"."', '"é"')})"
      when 19 then "#{x}.to_sym.to_s"
      when 20 then "(\"%s|%s\" % [#{x}, #{value(d + 1)}])"
      when 21 then "#{x}.chars.last.to_s"
      when 23 then "#{x}.lines(#{pk('"a"', '"é"', '""')}).last.to_s"
      when 24 then "#{x}.#{pk('partition', 'rpartition')}(#{pk('"a"', '"é"', '/./')})[#{pk(0, 1, 2)}]"
      when 25 then "#{x}.#{pk('delete_prefix', 'delete_suffix', 'delete', 'squeeze', 'chomp')}(#{pk('"a"', '"é"', '"\xe3"', '"b"')})"
      when 22 then "#{x}.split(#{pk('""', '"a"', '/a/')}).first.to_s"
      else x
      end
    end

    def stmt(d)
      v = var
      case @r.rand(d > 1 ? 14 : 17)
      when 0, 1, 2 then "#{v} = #{value}"
      when 3, 4, 5 then "#{v} = #{v}.dup; #{v} << #{pk(value, 'i', '100', '0x3042')}"
      when 6 then "log << (#{value} == #{value}) << (#{var} <=> #{var})"
      when 7 then "log << #{var}.size << #{value}.size"
      when 8 then "log << h[#{value}]; h[#{value}] = i"
      when 9 then "#{v} = #{v}.dup; #{v}.setbyte(#{pk(0, -1)}, #{pk('0x61', '0xc3', '0xa9', '0xff')}) unless #{v}.empty?"
      when 10 then "#{v} = #{v}.dup; #{v}[#{pk('0', '0, 1', '-1', '0, 0', '1..')}] = #{value}"
      when 11 then "log << #{var}.#{pk('index', 'include?', 'start_with?', 'end_with?', 'eql?', 'casecmp', 'count')}(#{value})"
      when 12 then "log << (#{var} =~ #{pk('/a/', '/é/', '/./', '/\w+/', '/[^a]/', '/\xff/n')})"
      when 13 then "#{v} = #{v}.dup; #{v}.#{pk('clear', 'concat("x", "é")', 'force_encoding("UTF-8")', 'force_encoding("BINARY")', 'insert(0, "é")', 'prepend("a")', 'chop!', 'upcase!', 'replace("é")', 'force_encoding("BINARY") << 200', 'bytesplice(0, 1, "é")', 'insert(-1, "\x81")')}"
      when 14 then "if #{pk("#{var}.ascii_only?", "#{var}.valid_encoding?", 'i.odd?', "#{var} == #{var}")}\n#{body(d + 1)}else\n#{body(d + 1)}end"
      when 15 then "#{var}.each_char { |x| #{v} = #{pk('x', "#{v} + x", '"é#{x}"')} }"
      else "2.times do |j|\n#{body(d + 1)}end"
      end + "\n"
    end

    # A statement that raises is logged, and the ones after it run.
    def body(d) = Array.new(@r.rand(1..3)) { "begin\n#{stmt(d)}rescue EncodingError, ArgumentError, RangeError, IndexError => e\nlog << e.class << e.message.b[0, 80]\nend\n" }.join

    def generate
      @out << "# jitfuzz seed=#{@seed} family=strings_mix"
      @out << <<~'RUBY'.chomp
        def seen(s) = [s.valid_encoding?, s.ascii_only?, s.size, s.hash, (s.upcase rescue 0), (s =~ /[a\xff]/n rescue 0), (s + "é" rescue 0)]
        def stale(x)
          f = x.bytes.pack("C*").force_encoding(x.encoding)
          " STALE" unless f == x && seen(f) == seen(x)
        end
        def show(x) = x.is_a?(String) ? "#{[x.b[0, 40], x.encoding.to_s, x.size, x.bytesize, x.valid_encoding?, x.ascii_only?].inspect}#{stale(x)}" : x.inspect
      RUBY
      n = @r.rand(1..2)
      n.times do |k|
        @out << "def m#{k}(a, b, i, log, h)\nc = #{lit}\nd = #{lit}\n#{Array.new(@r.rand(2..4)) { body(0) }.join}[a, b, c, d]\nend"
      end
      pool = Array.new(@r.rand(3..6)) { lit }.join(', ')
      @out << "i = 0\nh = {}\nwhile i < #{pk(*TURNS)}\npool = [#{pool}]"
      n.times do |k|
        @out << "log = []\nr = m#{k}(pool[i % pool.size], pool[(i / #{pk(1, 7, 31)}) % pool.size], i % 64, log, h)"
        @out << 'puts "#{i} #{r.map { |x| show(x) }.join(" ")} #{log.first(12).map { |x| show(x) }.join(" ")}"'
      end
      @out << "h.clear if h.size > 40\ni += 1\nend"
      @out << 'puts h.size'
      "#{@out.join("\n")}\n"
    end
  end
end
