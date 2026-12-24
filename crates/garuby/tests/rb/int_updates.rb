# A signal's handler (63: interrupt stress sends it) writes the variables that the program is updating.  CRuby looks for
# signals at branches and returns, so it never comes between the reads of an expression without either and its
# store: no update is lost, and two reads agree.  Each line is the number of those that went wrong.
$n = $m = 0
$h = 0
$a = [0, 0]
class O
  attr_accessor :n
  def initialize = @n = 0
  def up = @n += 1
  def up_if(c) = (@n += 1 if c)
  def up2
    @n += 1
    @n = @n + 1
  end
end
$o = O.new
loc = 0
trap(63) do
  $h += 1
  $n += 1
  $m += 1
  $a[0] += 1
  $a[1] += 1
  $o.n += 1
  loc += 1
end
def same(x) = x == $n
def same2(x, y) = [x == $n, y == $m] == [true, true]
def id(x) = x
def check(name)
  $o = O.new
  # (after `new`: a signal may come when it returns)
  $a = [0, 0]
  $n = $m = $h = 0
  r = yield
  puts "#{name}: #{r}"
end
K = 700
check("until") { i = 0; until i == K; $n += 1; i += 1; end; $n - i - $h }
check("while true") { i = 0; while true; $n += 1; i += 1; break if i >= K; end; $n - i - $h }
check("times") { K.times { $n += 1 }; $n - K - $h }
check("each") { (1..K).to_a.each { |x| $n += 1 }; $n - K - $h }
check("begin end while") { i = 0; begin; $n += 1; i += 1; end while i < K; $n - i - $h }
check("array") { i = 0; while i < K; $a[0] += 1; i += 1; end; $a[0] - i - $h }
check("ivar") { i = 0; while i < K; $o.up; i += 1; end; $o.n - i - $h }
check("ivar if") { i = 0; while i < K; $o.up_if(i >= 0); i += 1; end; $o.n - i - $h }
check("ivar twice") { i = 0; while i < K; $o.up2; i += 1; end; $o.n - 2 * i - $h }
check("attr") { i = 0; while i < K; $o.n += 1; i += 1; end; $o.n - i - $h }
check("succ") { i = 0; while i < K; $n = $n.succ; i += 1; end; $n - i - $h }
check("float") { i = 0; $n = 0.0; $h = 0; while i < K; $n += 1.0; i += 1; end; ($n - i - $h).to_i }
check("bignum") { i = 0; $n = 1 << 70; $h = 0; while i < K; $n += 1; i += 1; end; $n - (1 << 70) - i - $h }
check("argument") { i = 0; while i < K; id($n += 1); i += 1; end; $n - i - $h }
check("index and value") { i = 0; while i < K; $a[id(0)] += 1; i += 1; end; $a[0] - i - $h }
check("reads agree") { bad = i = 0; while i < K; r = $n == $m; bad += 1 unless r; i += 1; end; bad }
check("reads agree in a branch") { bad = i = 0; while i < K; bad += 1 if $n != $m; i += 1; end; bad }
check("argument and callee") { bad = i = 0; while i < K; bad += 1 unless same($n); i += 1; end; bad }
check("two arguments") { bad = i = 0; while i < K; bad += 1 unless same2($n, $m); i += 1; end; bad }
check("ternary") { i = 0; while i < K; $n += 1; x = i.odd? ? 1 : 2; $n += x - x; i += 1; end; $n - i - $h }
i = 0
$h = 0
loc = 0
while i < K
  loc += 1
  i += 1
end
puts "captured local: #{loc - i - $h}"
