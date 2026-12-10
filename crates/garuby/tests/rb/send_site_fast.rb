# A call site of `send` / `__send__` whose cache holds the builtin goes to send_symbol from
# send_op_other (Cache::fast SEND_SYMBOL): what it must still see.
class A
  OPS = [[:add, 1], [:sub, 2], [:priv], [:kw, 1], [:many, 1, 2, 3]]
  def initialize = @n = 0
  def add(x) = @n += x
  def sub(x) = @n -= x
  private def priv = "priv #{@n}"
  def kw(x, k: 5) = x + k
  def many(*a) = a.sum
  def blk = yield(10)
  def run(i) = send(*OPS[i])
  def run2(i) = __send__(*OPS[i])
  def run_blk = send(:blk) { |v| v + 1 }
  def run_kw = send(:kw, 1, k: 2)
  def run_name(name, *a) = send(name, *a)
end
a = A.new
6.times { |i| p a.run(i % 5) }
5.times { |i| p a.run2(i) }
3.times { p a.run_blk }
3.times { p a.run_kw }
p a.run_name(:add, 3), a.run_name(:priv)
begin
  a.run_name(:nope)
rescue NoMethodError => e
  puts e.message
end
begin
  a.run_name(:add)
rescue ArgumentError => e
  puts e.message
end
begin
  a.run_name("add", 1)
rescue => e
  p e.class
end
p a.run_name("add", 1)
class A
  def send(*a) = "own send #{a.inspect}"
end
p a.run(0), a.run2(0)
class B
  def run(x, name, *a) = x.send(name, *a)
end
b = B.new
3.times { p b.run(5, :+, 1), b.run(:sym, :to_s), b.run([1, 2], :size) }
