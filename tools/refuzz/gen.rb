# Random patterns and texts for run.rb, by seed.  Ruby's whole syntax, but rarely the parts that make a pattern an error.
module ReGen
  LITS = %w[a b c ab abc x1 _ - 0 12 . é あ ß ss ſ K k ﬁ fi İ Ǆ Σ ς \n \t].freeze
  CLASSES = ['[a-c]', '[^a]', '[^ab\n]', '[[:alpha:]]', '[[:^alpha:]b]', '[a-z&&[^b]]', '[ab&&bc]', '[^a-c&&b-z]', '[\w&&[^a]]', '[\d_]', '[あ-ん]', '[é-ü]', '[^é]',
             '[[:punct:]]', '[[:upper:]a]', '[[:word:]]', '[[ab]c]', '[\p{Hiragana}a]', '[^\p{Alpha}]', '[a\-b]', '[-a]', '[a-]', '\w', '\W', '\d', '\D', '\s', '\S', '\h', '\H',
             '\p{Alpha}', '\P{Alpha}', '\p{^Alpha}', '\p{Lu}', '\p{Ll}', '\p{Hiragana}', '\p{Katakana}', '\p{Han}', '\p{Emoji}', '\R', '\X', '.', '.', '.'].freeze
  ANCHORS = ['^', '$', '\A', '\z', '\Z', '\b', '\B', '\G', '\K'].freeze
  QUANTS = ['*', '+', '?', '*?', '+?', '??', '*+', '++', '?+', '{2}', '{1,2}', '{2,}', '{,2}', '{0,1}?', '{2,3}?', '{0}', '{1,30}', '{3,40}?'].freeze
  TEXT = ['a', 'b', 'c', 'ab', 'abc', 'x', 'y', '1', '12', '_', '-', '.', ' ', "\n", "\n", 'é', 'É', 'あ', 'ア', '漢', 'ß', 'SS', 'ss', 'ſ', 'K', 'k', 'ﬁ', 'fi', 'FI', 'İ', 'i', 'ǆ', 'Ǆ', 'σ', 'ς', 'Σ',
          '👍', "‍", '🏽', "\r\n", "é", "\t", 'aaa', 'abab', 'aabb', '²'].freeze

  class G
    def initialize(seed) = (@r = Random.new(seed))
    def pick(a) = a[@r.rand(a.size)]
    def chance(n) = @r.rand(100) < n

    # style: 0 any, 1 ASCII without what refers (the matches that can be memoized)
    def pattern
      @style = @r.rand(3) == 0 ? 1 : 0
      @n = 0
      @names = []
      @named = @style == 0 && chance(20)
      s = alt(@r.rand(1..4))
      s = "(?i)#{s}" if chance(4)
      [s, (chance(20) ? 1 : 0) | (chance(6) ? 2 : 0) | (chance(15) ? 4 : 0)]
    end

    def alt(d) = Array.new(chance(25) ? 2 + @r.rand(2) : 1) { cat(d) }.join('|')
    def cat(d) = Array.new(1 + @r.rand(d > 2 ? 4 : 3)) { quantified(d) }.join

    def quantified(d)
      a = atom(d)
      return a if ANCHORS.include?(a) || a.start_with?('(?=', '(?!', '(?<=', '(?<!')
      return a unless chance(45)
      a = "(?:#{a})" if a.size > 1 && !a.start_with?('(', '[', '\\') && chance(50)
      q = pick(QUANTS)
      a + q + (chance(3) ? pick(QUANTS) : '')
    end

    def group(d)
      if @named
        n = "n#{@names.size}"
        n = pick(@names) if !@names.empty? && chance(10)
        @names << n
        "(?<#{n}>#{alt(d)})"
      else
        @n += 1
        "(#{alt(d)})"
      end
    end

    def atom(d)
      x = @r.rand(100)
      if d <= 0 || x < 35
        l = pick(@style == 1 ? LITS[0, 11] : LITS)
        return l.dup if l.start_with?('\\')
        return l == '.' ? '\.' : l
      end
      return pick(@style == 1 ? CLASSES[0, 9] + %w[\w \W \d \s . .] : CLASSES) if x < 55
      return pick(ANCHORS[0, @style == 1 ? 7 : 9]) if x < 62
      return group(d - 1) if x < 77
      return "(?:#{alt(d - 1)})" if x < 83
      return "(?>#{alt(d - 1)})" if x < 86
      return "(?=#{alt(d - 1)})" if x < 88
      return "(?!#{alt(d - 1)})" if x < 90
      return "(?<#{pick(%w[= !])}#{pick(['a', 'ab|c', 'é', '[a-c]', '\w', '\b', 'a.', '^', '(?:ab)', 'x|(?:b)', 'あ'])})" if x < 93 || @style == 1
      ref = @named ? (@names.empty? ? 'a' : "\\k<#{pick(@names)}>") : (@n == 0 ? 'a' : "\\#{1 + @r.rand(@n)}")
      return ref if x < 95
      if x < 96
        return 'a' if @named ? @names.empty? : @n == 0
        return @named ? "(?(<#{pick(@names)}>)#{cat(d - 1)}|#{cat(d - 1)})" : "(?(#{1 + @r.rand(@n)})#{cat(d - 1)}|#{cat(d - 1)})"
      end
      return "(?~#{alt(d - 1)})" if x < 97
      return pick(['(?i:%s)', '(?m:%s)', '(?-i:%s)', '(?a:%s)', '(?u:%s)', '(?d:%s)', '(?x: %s )']) % alt(d - 1).gsub('%', '%%') if x < 98
      @named ? (@names.uniq.size == @names.size && !@names.empty? ? "\\g<#{pick(@names)}>?" : 'b') : (@n > 0 ? "\\g<#{1 + @r.rand(@n)}>?" : 'b')
    end

    def text
      t = @style == 1 ? TEXT.select(&:ascii_only?) : TEXT
      return Array.new(1 + @r.rand(3)) { pick(t) }.join * @r.rand(4..40) + pick(t) if chance(12)
      Array.new(@r.rand(12)) { pick(t) }.join
    end
  end
end
