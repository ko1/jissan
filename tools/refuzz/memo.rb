# ruby memo.rb FROM TO: patterns for the memory of failures (run.rb --case memo; from the review of 2026-12-24): loops whose
# turns may be empty, counted repeats, runs with bounds, lazies, in look-arounds and atomic groups that are entered from
# several places and left again; small alphabets, texts of 1 to 11 and of 20 to 70 characters.
class NullableG
  Q1 = %w[* + ? *? +? ?? *+ ++ ?+ {2} {1,2} {2,} {,2} {0,3} {1,3}? {2,4} {3,}? {0,2}? {1,12} {2,11}? {3,}].freeze
  def initialize(s) = (@r = Random.new(s); @cap = @r.rand(3) == 0; @nest = 0; @rep = 0)
  def pick(a) = a[@r.rand(a.size)]
  def ch = pick(%w[a b c a b d . [ab] [^a] [bc] \w \n])
  def alt(d) = Array.new(@r.rand(100) < 45 ? 2 + @r.rand(2) : 1) { cat(d) }.join('|')
  def cat(d) = (n = @r.rand(4); n == 0 && @r.rand(2) == 0 ? '' : Array.new([n, 1].max) { piece(d) }.join)
  def piece(d)
    x = @r.rand(100)
    if d <= 0 || x < 38
      a = ch
      a += pick(Q1) if @r.rand(100) < 45
      return a
    end
    return pick(['^', '$', '\b', '\B', '\A', '\z', '\G', '(?<=a)', '(?<!b)', '(?<=a|bc)', '(?<!a|bc)', '(?=b)', '(?!c)']) if x < 46
    if x < 74
      q = @r.rand(100) < 70 ? pick(Q1) : ''
      big = @r.rand(100) < 25 ? (@r.rand(2) == 0 ? '(?:|abcabcabcabcabcabcabcabcabcabcabcabcabcabcabcabcabcabcabcabc)' : '') : ''
      open = @cap && @nest == 0 && @r.rand(3) == 0 ? '(' : '(?:'
      return "#{open}#{alt(d - 1)}#{big})#{q}"
    end
    return "a" if @nest < 0
    if x < 84
      return "b?" if @nest != 0
      @nest = -1
      s = "(?>#{alt(d - 1)})"
      @nest = 0
      return s + (@r.rand(4) == 0 ? pick(Q1) : '')
    end
    o = @nest
    @nest += 1
    s = x < 93 ? "(?=#{alt(d - 1)})" : x < 98 ? "(?!#{alt(d - 1)})" : "(?<!#{pick(%w[a ab [ab]c (?:a|b)])})"
    @nest = o
    s
  end
  # what is entered from several places and left again after it matched
  def pattern
    case @r.rand(8)
    when 0, 1, 2 then return pattern0
    when 3 then return around
    when 4 then return behind
    when 5 then return captured
    end
    loop1 = "(?:#{Array.new(2 + @r.rand(2)) { Array.new(1 + @r.rand(3)) { x = pick(%w[a b c d a? b? d? c? (?:d|) (?:b|) (?:d?|b?) [ab] [ab]? a* b*? c{0,2} (?<=a) (?!c) \\b]); x }.join }.join('|')})#{pick(%w[* + *? {2,} {3,12} {2,4} * +? {0,11} {12} {1,3}?])}"
    @nest = 1
    tail = pick(['c', 'c', 'b', '\z', '$', 'cb?', ''])
    head = pick(['\A[ab]*', '[abc]*', '\A[abc]*?', '(?:a|b|ab)*', 'a*', '(?:ab?|c)+', '\A(?:a|b){0,12}', '\A[ab]{1,12}', '\A[abc]{0,12}?'])
    open = pick(['(?=', '(?=', '(?>', '(?!', '(?:'])
    @nest = 0
    head + open + loop1 + tail + ')' + pick(['ab', 'b', 'c', 'a', 'abc', '', 'ca', '[ab]c', 'aa', 'bb', '\z', 'a?b\z', '[abc]\z'])
  end
  # atomic groups and possessive runs in loops whose turn may be empty: what follows the group depends on the loop
  def around
    bit = -> { pick(%w[a? b? a* b* c? a b (?:a|) [ab]? [ab]* a{0,2} b*? a??]) }
    atom = -> { pick(["(?>#{bit[]}#{bit[]})", "(?>#{bit[]}|#{bit[]})", "(?>(?:#{bit[]}|#{bit[]})*)", "(?>[ab]*)", "a*+", "[ab]*+", "(?>(?:#{bit[]}(?>#{bit[]}))*)"]) }
    turn = -> { Array.new(2 + @r.rand(3)) { @r.rand(2) == 0 ? atom[] : bit[] }.join }
    loops = "(?:#{Array.new(1 + @r.rand(3)) { turn[] }.join('|')})#{pick(%w[* * + *? {2,}])}"
    loops = "(?:#{loops}#{pick(['', 'a', 'b?', 'c?'])})#{pick(%w[* + *?])}" if @r.rand(2) == 0
    pick(['', '', 'a*', '[ab]*', '\\A']) + loops + pick(['c', '\\z', 'b\\z', 'cb?', 'ab\\z', '(?<=b)c', '\\b', ''])
  end
  # look-behinds that choose, in such loops: they look at places before the one where the loop is
  def behind
    back = -> { pick(['(?<=ba|ab)', '(?<=ab|bb|aa)', '(?<=b(?:a|b))', '(?<=a|b)', '(?<=(?:a|b)c)', '(?<!ab|ba)', '(?<=[ab]b|ca)', '(?<=a(?:|))', '\\b', '\\B', '\\G', '^']) }
    bit = -> { pick(%w[a* b? a? b a c c? [ab]* b*? (?:a|) a{0,2} ab]) }
    turn = -> { Array.new(1 + @r.rand(3)) { bit[] }.join + (@r.rand(3) == 0 ? '' : back[]) + (@r.rand(3) == 0 ? bit[] : '') }
    loops = "(?:#{Array.new(1 + @r.rand(3)) { turn[] }.join('|')})#{pick(%w[* * + *? {2,} {1,9}])}"
    open = pick(['(?!', '(?=', '(?>', '(?:', '(?:'])
    pick(['\\A[abc]*', '[ab]*', 'a*', '']) + open + loops + pick(['\\z', 'c', 'c\\z', 'b', '']) + ')' + pick(['', 'c', 'b', '\\z', 'ab', '[abc]*\\z'])
  end
  # groups in counted loops: a turn that changed one is not empty
  def captured
    bit = -> { pick(['(a?)', '(b??)', '(a*)', '()', '(x??)', '(a|)', 'a?', 'c?', 'b*', '(?:(b)|a?)', '(c)?', '(a??b?)']) }
    loops = "(?:#{Array.new(1 + @r.rand(2)) { Array.new(1 + @r.rand(3)) { bit[] }.join }.join('|')})#{pick(%w[{3,40}? {2,} {3,12} {1,4} * + {3,}? {2,5}? *? {4}])}"
    loops = "(?:#{loops}#{pick(['', 'a?', 'c'])})#{pick(%w[* + {2,3}])}" if @r.rand(3) == 0
    pick(['', '\\A', '[ab]*', 'a?']) + loops + pick(['c', '\\z', 'b', 'cb', '-', 'aa'])
  end
  def pattern0 = cat(3) + (@r.rand(3) == 0 ? pick(['\z', '$', 'c\z', '\K' + ch]) : '')
  def text(long) = (a = pick([%w[a b], %w[a b c], ['a', 'b', 'c', "\n"], %w[a a a b]]); Array.new(long ? @r.rand(20..70) : @r.rand(1..11)) { pick(a) }.join)
end
from, to = ARGV.map(&:to_i)
$VERBOSE = nil
Regexp.timeout = 0.5
$stdout.sync = true
(from..to).each do |s|
  g = NullableG.new(s)
  src = g.pattern
  begin
    re = Regexp.new(src)
  rescue RegexpError => e
    next puts("#{s} [#{e.message.inspect}]")
  end
  out = [Regexp.linear_time?(re)]
  (Array.new(4) { g.text(false) } + Array.new(3) { g.text(true) }).each do |t|
    m = re.match(t)
    out << [t, m && (0...m.size).map { |i| m.offset(i) }, re.match?(t), t.scan(re).size, t.rindex(re)]
  rescue Regexp::TimeoutError
    break out = ["TIMEOUT"]
  end
  puts "#{s} #{src.inspect} #{out.inspect}"
end
