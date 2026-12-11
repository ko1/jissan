# Math exists in CRuby: `module Math` reopens it.
module Math
  def self.sqrt(x) = :mine
end
p Math.sqrt(4)
p Math.cbrt(8)
p Math.hypot(3, 4)
class Integer
  def to_c = :mine_to_c
end
p Complex(1, 2)
p 3.to_c
p Complex(1, 2).real
class String
  def encoding = :mine_enc
end
p Encoding::UTF_8
p "a".encoding
p "a".force_encoding("UTF-8").bytes
