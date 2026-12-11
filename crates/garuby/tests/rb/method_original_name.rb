class C
  def foo; 1; end
  alias_method :bar, :foo
  alias_method :baz, :bar
  define_method(:dm) { 2 }
  alias_method :dm2, :dm
  attr_reader :at
  alias_method :at2, :at
end
p C.instance_method(:foo).original_name
p C.instance_method(:bar).original_name
p C.instance_method(:baz).original_name
p C.new.method(:bar).original_name
p C.new.method(:bar).name
p C.new.method(:dm2).original_name
p C.new.method(:at).original_name
p [].method(:map).original_name
p [].method(:collect).original_name
