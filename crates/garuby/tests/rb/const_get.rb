# Module#const_get with a Symbol, a String and a path (A::B)
def t
  p yield
rescue => e
  puts "#{e.class}: #{e.message}"
end
module M
  X = 1
  class Video; end
  module N
    Y = 2
  end
  module Inc
    W = 5
  end
  include Inc
end
class C
  Z = 3
end
class D < C
  include M
end
t { M.const_get(:X) }
t { M.const_get("X") }
t { M.const_get(:Video) }
t { [:Video, :N].map { |k| M.const_get(k) } }
t { M.const_get("N::Y") }
t { Object.const_get("M::N::Y") }
t { Object.const_get(:M) }
t { Object.const_get("::M::N") }
t { M.const_get("::C") }
t { M.const_get(:String) }
t { M.const_get("N::String") }
t { M.const_get(:W) }
t { M.const_get(:W, false) }
t { M.const_get(:Nope) }
t { M.const_get("N::Nope") }
t { M.const_get("X::Y") }
t { M.const_get("X::Y::Z") }
t { M.const_get("X::y") }
t { M.const_get(:x) }
t { M.const_get("x") }
t { M.const_get("N::x") }
t { M.const_get("x::N") }
t { M.const_get("") }
t { M.const_get("N::") }
t { M.const_get("::") }
t { M.const_get("M::") }
t { M.const_get("N::::X") }
t { M.const_get(:"N::X") }
t { M.const_get("X?") }
t { M.const_get(1) }
t { M.const_get(:X, false) }
t { D.const_get(:Z) }
t { D.const_get(:Z, false) }
t { D.const_get(:X) }
t { D.const_get(:X, false) }
t { D.const_get(:W) }
t { M.const_get(:String, false) }
t { D.const_get(:String) }
t { D.const_get("C::Z") }
t { D.const_get("C::String") }
t { M::N.const_get(:X) }
t { M.const_get("N::X") }
t { Object.const_get(:M).const_get(:X) }
t { Object.const_get("Nope") }
t { Object.const_get("::Nope") }
t { M.const_get("::X") }
t { M.const_get("Nope::X") }
t { M.const_get("Video::Nope") }
t { M.const_get(:X, true, 3) }
t { M.const_get }
t { C.const_get("Z") }
t { Object.const_get(:Integer) }
