# patterns on objects with #deconstruct / #deconstruct_keys; Const(...) and Const[...]
class Point
  attr_reader :x, :y
  def initialize(x, y)
    @x = x
    @y = y
  end
  def deconstruct
    $log << :deconstruct
    [x, y]
  end
  def deconstruct_keys(keys)
    $log << [:keys, keys]
    {x: x, y: y}
  end
end
$log = []

def where(pt)
  case pt
  in Point[0, 0] then :origin
  in Point[x, 0] then [:x_axis, x]
  in Point(0, y) then [:y_axis, y]
  in [x, y] then [:point, x, y]
  end
end
p where(Point.new(0, 0)), $log
$log.clear
p where(Point.new(5, 0)), $log
$log.clear
p where(Point.new(3, 4)), $log
$log.clear

p(case Point.new(1, 2); in Point(x:, y:) then [x, y]; end, $log)
$log.clear
p(case Point.new(1, 2); in {x: 1, **rest} then rest; end, $log)
$log.clear
p(case Point.new(1, 2); in Point(x:, **nil) then x; else :extra; end, $log)
$log.clear
p(case "str"; in Point[a, b] then :point; else :not_point; end)
p(case Point.new(1, 2); in [*, 2, *] then :found; end)

# deconstruct is called once for the subject of a case/in (CRuby caches it)
$log.clear
r = case Point.new(7, 8)
    in [1, _] then :a
    in [*, 9, *] then :b
    in [7, y] then y
    end
p r, $log.size

# not deconstructable: those patterns do not match
o = Object.new
p(case o; in [] then :arr; in {} then :hash; else :neither; end)

# what deconstruct and deconstruct_keys return is checked
class Bad
  def deconstruct = 1
  def deconstruct_keys(_) = [1]
end
begin
  case Bad.new; in [x] then x; end
rescue TypeError => e
  p [e.class, e.message]
end
begin
  case Bad.new; in {a:} then a; end
rescue TypeError => e
  p [e.class, e.message]
end

# a singleton deconstruct on an Array is used
a = [1, 2]
def a.deconstruct = [3, 4]
p(case a; in [3, 4] then :singleton; else :no; end)
h = {a: 1}
def h.deconstruct_keys(k) = {b: 2}
p(case h; in {b: 2} then :singleton_keys; else :no; end)
p [1].deconstruct, {a: 1}.deconstruct_keys(nil)
