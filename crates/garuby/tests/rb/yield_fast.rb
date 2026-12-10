# yield and builtin block calls through Vm::enter_block_fast: what it takes and what it leaves.
def y0 = yield
def y1(a) = yield(a)
def y2(a, b) = yield(a, b)
def y3(a, b, c) = yield(a, b, c)
p y0 { 1 }
p y1(1) { |x| x }
p y1(1) { |x, y| [x, y] }
p y1([1, 2]) { |x, y| [x, y] }
p y1([1, 2]) { |x| x }
p y2(1, 2) { |x| x }
p y2(1, 2) { |x, y| [x, y] }
p y2(1, 2) { |x, y, z| [x, y, z] }
p y3(1, 2, 3) { |x, y = 9| [x, y] }
p y1(1) { |x, y = 9| [x, y] }
p y2(1, 2) { |*r| r }
p y2(1, 2) { |x, *r| [x, r] }
p y2(1, 2) { |x, (y, z)| [x, y, z] }
p y1(4) { it + 1 }
p y2(4, 5) { _1 + _2 }
p y1(3, &:succ)
p y2(1, 2, &->(a, b) { a + b })
begin
  y1(1, &->(a, b) { a + b })
rescue ArgumentError => e
  puts e.message
end
begin
  y0
rescue LocalJumpError => e
  puts e.message
end
p [1, 2, 3].map { |x| x * 2 }
p [[1, 2], [3, 4]].map { |a, b| a + b }
p [1, 2].each_with_index.map { |x, i| x * i }
s = 0
10.times { |i| s += i }
p s
p (y1(1) { |x| break x + 100 })
def find_it = [1, 2, 3].each { |x| return x * 10 if x == 2 }
p find_it
def bt = yield
begin
  bt { raise "in block" }
rescue => e
  puts e.message
  puts e.backtrace.size >= 2
end
def deep(n) = n == 0 ? yield(n) : deep(n - 1) { |x| yield(x + 1) }
p deep(50) { |x| x }
class K
  def initialize = @v = 7
  def each = yield(@v)
  def get = each { |v| [self.class, v, @v] }
end
p K.new.get
def kw_yield = yield(1, k: 2)
p kw_yield { |a, k: 0| [a, k] }
p kw_yield { |a, b| [a, b] }
