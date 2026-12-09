D = Data.define(:a, :b)
d = D.new(1, 2)
p d.frozen?
p d.instance_variables
p D.members
p d.to_h { |k, v| [k.to_s, v] }
E = Data.define
p E.new.instance_variables
class F < D; def initialize(a:, b: 3) = super; end
p F.new(a: 1).instance_variables, F.new(a: 1)
