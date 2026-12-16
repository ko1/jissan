class SubA < Array; end
class SubH < Hash; end
sa = SubA.new; sa << 1
sa.instance_variable_set(:@v, 7)
d = sa.dup
p d.class, d, d.instance_variable_get(:@v), d.equal?(sa)
sh = SubH.new(5); sh[:a] = 1
sh.instance_variable_set(:@w, 8)
e = sh.dup
p e.class, e, e[:zz], e.instance_variable_get(:@w)
p [1].dup.class, {a: 1}.dup.class, [1].freeze.dup.frozen?
class CopyA < Array
  def initialize_copy(o)
    super
    @copied = true
  end
  attr_reader :copied
end
p CopyA.new([1]).dup.copied, CopyA.new([1]).clone.class
class MyArr < Array; end
p MyArr.new([1]).clone.class, MyArr[2].clone(freeze: true).frozen?
class T < String; def inspect = "T!"; end
h = {}
h[T.new("b")] = 1
p h, h.keys[0].class, h.keys[0].frozen?
class PR < Range; def inspect = "rr"; end
r = PR.new(1, 2)
p r, r.class, r.to_a, r == (1..2), (1..2) == r
p PR.new(1, 2).eql?(PR.new(1, 2))
