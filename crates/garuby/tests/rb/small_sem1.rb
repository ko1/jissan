# Integer#pow(e, m) with redefined operators; retry where it is invalid; dup of a core class; no threads
def t = (yield rescue "#{$!.class}: #{$!.message.lines.first.chomp}")
[[5, 3, 1000], [2, 0, 1], [2, 0, 7], [-3, 5, 7], [3, 5, -7], [-3, 5, -7], [2**70, 2**65, 10**20 + 39], [2**70, 3, -(2**66)], [0, 0, 5], [7, 1, 7], [2147483648, 3, 1000]].each { |b, e, m| p b.pow(e, m) }
p t { 2.pow(-1, 5) }, t { 2.pow(1.5, 5) }, t { 2.pow(2, 0) }, t { 2.pow(2, 1.0) }, 2.pow(10), 2.pow(-1), t { 2.pow(2, nil) }
[Time, File, Dir].each { |c| d = c.dup; p d.name, d.equal?(c), d.superclass == c.superclass }
c = Time.dup
p c.now.class == c, c.at(5).dup.to_i, c.at(5).clone.to_i, Time.clone.at(7).to_i
["begin; raise 'r'; rescue; [1].each { retry }; end", "begin; raise 'r'; rescue; -> { retry }; end", "begin; 1; ensure; retry; end", "retry",
 "begin; raise 'r'; rescue; begin; nil; ensure; retry; end; end"].each { |s|
  begin; eval(s); rescue SyntaxError => e; p [s, e.message.include?("Invalid retry")]; end
}
p eval("n = 0; begin; n += 1; raise 'r' if n < 3; n; rescue; begin; 1; ensure; begin; raise 'q' if (n += 1) < 9; rescue; retry; end; end; retry; end")
p eval("n = 0; begin; n += 1; raise 'r' if n < 3; n; rescue; begin; nil; rescue; else; retry; end; end")
class Integer
  def >>(o) = self + o
  def %(o) = 1
  def *(o) = 2
  def odd? = false
end
p 5.pow(3, 1000), 2147483648.pow(3, 1000)
