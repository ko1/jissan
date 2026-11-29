class Foo; end
class Bar < Foo; end
class Baz < Foo; end
p Foo.subclasses
p Bar.subclasses
c = Class.new(Foo)
p Foo.subclasses.size, Foo.subclasses.first == c
class << Foo; end
p Foo.subclasses.any?(&:singleton_class?)
p Foo.subclasses.first(2)
p Comparable.respond_to?(:subclasses)
p Integer.subclasses
