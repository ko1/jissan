p [0.bit_length, 1.bit_length, (-1).bit_length, (-2).bit_length, (-(2**64) - 1).bit_length]
p [0.gcd(-2), 0.lcm(0), (-(2**64)).gcd(6), (-(2**64)).lcm(6)]

class Integer
  alias_method :original_subtract, :-
  def >>(o) = original_subtract(o)
  def %(o) = 3
end

p 18446744073709551616.bit_length
p 5.gcd(5)
p 5.lcm(5)
