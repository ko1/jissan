# Array#flatten / flatten! / flat_map with elements that have to_ary (CRuby's rb_check_array_type).
class A
  def initialize(a) = @a = a
  def inspect = "A#{@a.inspect}"
  def to_ary
    $calls << @a.size
    Array.new(50) { "garbage" }  # allocates (a GC point under stress)
    @a.map { |x| x }             # a new Array each time
  end
end
$calls = []
x = [1, A.new([2, [3, A.new([4])]]), [5, A.new([])], 6]
p x.flatten
p $calls
$calls = []
p x.flatten(1)
p $calls
$calls = []
p x.flatten(2)
p $calls
p x.flatten(0).size
p [1, 2].flatten!
p [[1], 2].flatten!(0)
y = [1, A.new([2, 3])]
p y.flatten!
p y
p [1, 2].flat_map { |v| A.new([v, [v]]) }
p [1, 2].flat_map { |v| [v, [v]] }
p [1, 2].flat_map { |v| v }

class N; def to_ary = nil; end
n = N.new
p [1, n].flatten.size
p [1, n].flatten!
p [1].flat_map { n }.size

class Bad; def to_ary = 1; end
begin; [Bad.new].flatten; rescue TypeError => e; p e.message; end
begin; [1].flat_map { Bad.new }; rescue TypeError => e; p e.message; end

class Raiser; def to_ary = raise("boom"); end
begin; [1, [Raiser.new]].flatten; rescue => e; p e.message; end

# recursive
r = [1]; r << r
begin; r.flatten; rescue ArgumentError => e; p e.message; end
p r.flatten(1).size
class Self; def initialize(a) = @a = a; def to_ary = @a; end
s = []; s << Self.new(s)
begin; s.flatten; rescue ArgumentError => e; p e.message; end
p s.flatten(3).size
# the same object twice (not recursive)
o = A.new([7])
p [o, o, [o]].flatten

# method_missing / respond_to? are not to_ary
class MM; def method_missing(m, *a) = m == :to_ary ? [9] : super; end
p [MM.new].flatten.size

# subclass: result is an Array
class SubA < Array; end
p SubA[1, [2]].flatten.class
p [1, [SubA[2, [3]]]].flatten

# deeply nested
d = [0]
200.times { d = [d, A.new([1])] }
p d.flatten.size
begin; [1].flatten("x"); rescue TypeError => e; p e.message; end
begin; [1].freeze.flatten!; rescue => e; p e.class; end
begin; [[1]].freeze.flatten!(0); rescue => e; p e.class; end
p [[1]].flatten(nil)
p [[1]].flatten!(nil)
begin; [].flatten(1, 2); rescue ArgumentError => e; p e.message; end
begin; [1].freeze.flatten!("x"); rescue => e; p e.class; end
p [1].lazy.flat_map { A.new([2, [3]]) }.to_a
class En; include Enumerable; def each = yield(1); end
p En.new.flat_map { A.new([4]) }
p({ a: [1, [2]], b: A.new([3, [4]]) }.flatten)
p({ a: [1, [2]], b: A.new([3, [4]]) }.flatten(2))
p({ a: [1, [2]] }.flatten(-1))
p({ a: 1 }.flatten(0))
begin; { a: 1 }.flatten(nil); rescue TypeError => e; p e.message; end
