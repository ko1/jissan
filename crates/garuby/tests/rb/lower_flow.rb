# Control flow that the lowering looks through (empty blocks, phi copies, jumps).
def a(x, y, z) = (x && y && !z) ? 1 : 2
p [a(1, 2, nil), a(nil, 2, nil), a(1, false, nil), a(1, 2, 3)]
def o(x, y) = x || y
p [o(nil, 2), o(1, 2), o(false, nil)]
def w(ms)
  ms = ms - 1 while ms && ms > 2
  ms
end
p w(5)
def n(x)
  r = x&.succ
  r.nil? ? :none : r
end
p [n(nil), n(1)]
def u(x)
  return 1 unless x
  y = x < 8 ? x + 1 : x - 1
  y
end
p [u(nil), u(3), u(9)]
def s(x)
  if x
    :t
  elsif x.nil?
    :n
  end
end
p [s(1), s(nil), s(false)]
def e(x)
  begin
    raise "a" if x == 1
    x
  rescue => er
    er.message
  ensure
    p :ensure
  end
end
p [e(1), e(2)]
def r
  n = 0
  begin
    n += 1
    raise "x" if n < 3
    n
  rescue
    retry
  end
end
p r
def rd
  c = 0
  [1, 2].map { |v| c += 1; redo if c == 1; v * c }
end
p rd
def bt(x)
  if x
    raise "line"
  end
rescue => er
  er.backtrace[0].split(":")[1]
end
p bt(1)
i = 0
x = nil
while i < 5
  x = (i.even? && i > 0) ? i : x
  i += 1
end
p x
p [1, 2, 3].map { |v| v > 1 ? (v == 2 ? :two : :big) : :one }
def cyc(a, b)
  3.times { a, b = b, a }
  [a, b]
end
p cyc(1, 2)
def lp
  i = 0
  loop do
    i += 1
    next if i.odd?
    break i if i > 4
  end
end
p lp
