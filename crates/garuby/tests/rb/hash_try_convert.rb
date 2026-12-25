# actual (garuby 7df177e): NoMethodError: undefined method 'try_convert' for class Hash (net/http's `start` calls it)
# expected (CRuby): the Hash, what `to_hash` gives, or nil
class Sub < Hash; end
class Like; def to_hash = { a: 1 }; end
class Private; private def to_hash = { b: 2 }; end
class Nil; def to_hash = nil; end
class Bad; def to_hash = 5; end
class Missing
  def method_missing(n, *) = n == :to_hash ? { c: 3 } : super
  def respond_to_missing?(n, all) = n == :to_hash
end
h = { x: 1 }
s = Sub.new
p Hash.try_convert(h).equal?(h), Hash.try_convert(s).equal?(s)
p Hash.try_convert(Like.new), Hash.try_convert(Private.new), Hash.try_convert(Nil.new), Hash.try_convert(Missing.new)
p Hash.try_convert(nil), Hash.try_convert([[1, 2]]), Hash.try_convert("a"), Hash.try_convert(Object.new)
begin
  Hash.try_convert(Bad.new)
rescue TypeError => e
  puts e.message
end
p Sub.try_convert(h).class
n = 0
1000.times { |i| n += Hash.try_convert(i.even? ? h : i)&.size.to_i }
p n
