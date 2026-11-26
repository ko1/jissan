def fact(n)
  return 1 if n <= 1
  n * fact(n - 1)
end
p fact(20)

def gcd(a, b)
  while b != 0
    t = a % b
    a = b
    b = t
  end
  a
end
p gcd(1071, 462)

def even?(n)
  if n == 0 then true else odd?(n - 1) end
end
def odd?(n)
  unless n == 0 then even?(n - 1) else false end
end
p even?(10)
p odd?(10)

p -7 / 2
p -7 % 2
p 7 / -2
p(1 < 2 && 2 < 3)
p(nil || 5)
p(false && 1)
p !nil
p nil.nil?
p 1 == 1
p nil == false
x = if false then 1 end
p x
puts nil
puts 42
puts
p((1 + 2) * 3 - 4)
p 4611686018427387903
p(-4611686018427387904)
