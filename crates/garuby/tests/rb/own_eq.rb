def e(a, b) = a == b
def n(a, b) = a != b
p e(:a, :a), e(nil, nil), e(true, false), n(:a, :b), n(nil, false)
module K
  def ==(o) = :keq
end
Object.include K
p e(:a, :a), e(nil, nil), e(true, true), n(:a, :b), e(Object.new, 1)
class Symbol
  def ==(o) = :sym_redef
end
p e(:a, :a), n(:a, :a)
