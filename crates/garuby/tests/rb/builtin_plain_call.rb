# A builtin called plainly on a heap object is called by send_op_other itself (Cache::fast).
a = [1, 2, 3]
r = []
5.times { r << a.rotate!(1).dup << a.size << a.first(2) }
p r
def bad(a) = a.rotate!(1, 2)
begin
  bad(a)
rescue ArgumentError => e
  puts e.message, e.backtrace[0][/in .*/], e.backtrace[1][/in .*/]
end
h = {}
3.times { |i| h.store(i, i * 2) }
p h, h.fetch(1)
begin
  h.fetch(9)
rescue KeyError => e
  puts e.message
end
class Array
  alias orig_size size
  def size = :redefined
end
p a.size
class Array
  alias size orig_size
end
p a.size
s = +"ab"
4.times { s.concat("c") }
p s, s.length
x = [3, 1, 2]
p x.sort.map { |v| v * 2 }, x.each_slice(2).to_a
q = Object.new
def q.size = 42
p [q.size, a.size, q.size]
