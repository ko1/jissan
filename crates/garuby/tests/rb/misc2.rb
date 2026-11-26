# symbols
p :foo
p :foo?
p :+
p :[]
p :@iv
p :"with space"
p :a == :a
p :a == :b
p :a.class
puts :sym
p(def m1; end)
x = :ok
p x.to_sym

# case / when
def kind(n)
  case n
  when 0 then :zero
  when 1, 2 then :small
  when Integer then :int
  else :other
  end
end
p kind(0)
p kind(2)
p kind(99)
p kind(nil)
p kind(:x)
def sign(n)
  case
  when n < 0 then -1
  when n == 0 then 0
  else 1
  end
end
p sign(-5)
p sign(0)
p sign(7)
p(case 5 when 1 then 1 end)
def err_kind(e)
  case e
  when ZeroDivisionError then :zero_div
  when StandardError then :std
  end
end
begin
  1 / 0
rescue => e
  p err_kind(e)
end

# optional parameters
def opt(a, b = 10, c = a + b)
  a * 100 + b * 10 + c
end
p opt(1)
p opt(1, 2)
p opt(1, 2, 3)
begin
  opt
rescue ArgumentError => e
  p e
end
begin
  opt(1, 2, 3, 4)
rescue ArgumentError => e
  p e
end
def opt_only(a = 5)
  a
end
p opt_only
p opt_only(nil)
def call_block
  yield 1
end
p(call_block { |a, b = 7| a + b })
p(call_block { |a, b| b })

# begin ... end while / until
i = 0
begin
  i += 1
end while i < 0
p i
j = 10
begin
  j -= 3
end until j < 0
p j

# Integer methods
p 3 <=> 5
p 5 <=> 5
p 7 <=> 1
p(3 <=> nil)
p 3.succ
p 3.pred
p(-4.abs)
p 4.even?
p 4.odd?
p 0.zero?
p 2 ** 10
p 7.to_i
