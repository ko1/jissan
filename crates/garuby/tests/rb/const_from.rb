# `A::B` does not find Object's constants unless A is Object (CRuby: no top-level lookup).
p((String::Comparable rescue $!))
p((Comparable::String rescue $!))
p Object::String
module M; end
p((M::String rescue $!))
class Base
  X = 1
end
class Sub < Base; end
p Sub::X
p defined?(String::Comparable), defined?(Sub::X), defined?(Object::String)
Y = 2
class Sub
  p Y
end
p((Sub::Y rescue $!))
