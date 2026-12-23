# String#split by a Regexp, with a limit, captures, a block; start_with? of a Regexp; ^ at the end.
strs = ["", "a", "-a-b-", "--a--", " a  b ", "あ-い", "a\nb\n"]
res = [/-/, //, /(-)/, /\s*/, /(?=b)/, /(x)*/, /[a-z]/, /^/, /\b/, / /, /(-)?/, /a|/]
strs.each { |s| res.each { |r| [nil, 2, 3, -1].each { |l|
  $~ = nil
  x = l ? s.split(r, l) : s.split(r)
  m = $~
  y = []
  z = l ? s.split(r, l) { |q| y << q } : s.split(r) { |q| y << q }
  puts "#{s.inspect}.split(#{r.inspect}, #{l.inspect}) = #{x.inspect} #{m.inspect} #{y == x} #{z.equal?(s)}"
} } }
p "a b c".split { |x| p x }
p "a-b-c".split("-", 2) { |x| p x }
p "a-b-c".split(/-/) { |x| break x }
p "a1b2c".split(/\d/) { |x| p x, $~ }
%w[x y].each { |x| p x.start_with?("a", /x/), $~ }
p "abc".start_with?(/b/), "abc".start_with?(/a(.)/), $1, "a".start_with?, "a".end_with?("b", "a"), "abc".start_with?(/\Aab|b/), "abc".start_with?(/^(?=a)/)
begin; "abc".start_with?(1); rescue TypeError => e; p e.message; end
begin; "abc".squeeze(/a/); rescue TypeError => e; p e.message; end
begin; "abc".split(1); rescue TypeError => e; p e.message; end
begin; "abc".split(/a/, "x"); rescue TypeError => e; p e.message; end
p :abc.start_with?(/a/), "a-b".split(/-/, 1)
class S < String; end
p S.new("a-b").split(/-/).map(&:class)
"x"=~/x/; "ab".split(//); p $~; "ab".split(/b/, 1); p $~; "".split(/a/); p $~
p "a\n".gsub(/^/, ">"), "a\nb\n".scan(/^/).size, "a\n" =~ /^\z/, "\n\n".gsub(/^/, ">"), "" =~ /^/, "a\n".index(/^/, 1)
