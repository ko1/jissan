# yield, arguments, the value of the block
def twice
  yield 1
  yield 2
end
twice { |x| p x }
def pass(a, b)
  yield a, b
end
p pass(3, 4) { |x, y| x * 10 + y }
p pass(3, 4) { |x| x }          # extra arguments are dropped
p pass(3, 4) { |x, y, z| z }    # missing ones are nil
p(twice { })

# captured variables, read and written
sum = 0
5.times { |i| sum += i }
p sum
n = 10
1.upto(3) { |i| n = n + i }
p n
c = 0
3.downto(1) { |i| c = c * 10 + i }
p c

# nested blocks and environments of several levels
total = 0
3.times do |i|
  2.times do |j|
    total += i * 10 + j
  end
end
p total
def nest
  a = 1
  yield
  nil
  a
end
x = 0
2.times { |i| 3.times { |j| x = x + 1 } }
p x

# a block variable that an inner block captures
r = 0
3.times do |i|
  k = i * 100
  2.times { |j| r += k + j }
end
p r

# block_given?, yield without a block
def maybe
  if block_given?
    yield
  else
    nil
    0
  end
end
p maybe
p(maybe { 5 })
begin
  def noblock
    yield
  end
  noblock
rescue LocalJumpError => e
  p e
end

# next and break
p(pass(1, 2) { |a, b| next a + b; 99 })
v = 10.times { |i| break i * 100 if i == 3 }
p v
v = 3.times { |i| }
p v
def find_first(n)
  i = 0
  while i < n
    yield i
    i += 1
  end
  -1
end
p(find_first(10) { |i| break i if i * i > 20 })
p(find_first(3) { |i| })

# break out of a nested call: the call the block was given to returns
def outer_call
  r = find_first(100) { |i| break i + 1000 if i == 5 }
  r + 1
end
p outer_call

# return from a block returns from the method
def search(n)
  n.times { |i| return i * 2 if i == 4 }
  nil
  -1
end
p search(10)
p search(3)
def deep_return
  3.times { 3.times { |j| return j + 50 if j == 2 } }
  0
end
p deep_return

# ensure runs on break, next and return; rescue does not catch them
def ens1
  r = 5.times do |i|
    begin
      break i if i == 2
    ensure
      p i + 200
    end
  end
  r
end
def ens2
  3.times do |i|
    begin
      return 77 if i == 1
    rescue => e
      p 999
    ensure
      p i + 100
    end
  end
end
p ens1
p ens2
def ens3
  begin
    yield
  ensure
    p 300
  end
end
p(5.times { |i| ens3 { break i } if i == 2 })

# exceptions out of blocks
begin
  3.times { |i| raise ArgumentError if i == 1 }
rescue ArgumentError => e
  p e
end
p(2.times { |i| begin; raise TypeError; rescue TypeError; p i; end })

# loop, tap, then
i = 0
loop do
  i += 1
  break if i == 4
end
p i
p(loop { break 42 })
p 5.tap { |x| p x + 1 }
p(6.then { |x| x * 7 })

# numbered parameters and it
p(pass(2, 3) { _1 * _2 })
p(pass(4, 5) { it * 3 })

# ||= and &&=
a = nil
a ||= 5
a ||= 6
p a
b = 1
b &&= 2
p b
t = nil
t &&= 3
p t
cnt = nil
3.times { cnt ||= 0; cnt += 1 }
p cnt

# yield inside a block yields to the method's block
def each_twice
  2.times { |i| yield i }
end
each_twice { |i| p i + 10 }

# self in a block
class AppError < StandardError
  def run
    1.times { return code }
  end
  def code
    123
  end
end
begin
  raise AppError
rescue => e
  p e.run
end
