# Bindings outlive their frames and survive collections (run under GC stress by cargo test).
def make(i)
  s = "s#{i}"
  arr = [i, s]
  [-> { arr }, binding]
end
bs = (1..30).map { |i| make(i) }
garbage = (1..200).map { |i| "x" * i }
bs.each_with_index do |(f, b), i|
  b.local_variable_set(:s, "t#{i}")
  b.local_variable_set(:extra, [i] * 3)
end
GC.start
p bs.map { |f, b| [b.local_variable_get(:s), b.local_variable_get(:arr), b.local_variable_get(:extra).sum, b.receiver.class] }.last(3)
p bs.sum { |f, b| f.().size }
p garbage.size
def nested
  a = "a"
  [1, 2].map do |x|
    bb = "b#{x}"
    [3].map { |y| c = "c#{y}"; binding }.first
  end
end
ns = nested
GC.start
p ns.map { |b| [b.local_variables, b.local_variable_get(:a), b.local_variable_get(:bb), b.local_variable_get(:c)] }
