# What the program defined on Rational / Complex before their first use stays.
class Rational; def +(o) = :mine; def magnitude = :m; end
class Complex; def ==(o) = :mineq; def -@ = :neg; end
p 1r + 1, 1r - 1, 1r.magnitude, (-1r).abs, 1i == 1, -1i, 1i.conj

def probe
  p yield
rescue StandardError => e
  p [e.class, e.message]
end

# attr_* return the names, so that a visibility method takes them.
class Attrs
  p attr_writer(:a), attr_writer(:b, "c"), attr_reader(:a), attr_reader(:b, :c), attr_accessor(:d), attr_accessor(:e, :f), attr_accessor
  p private(attr_writer(:w)), private(attr_accessor(:x, :y)), protected(attr_reader(:z))
end
p Attrs.private_instance_methods(false).sort, Attrs.protected_instance_methods(false)
probe { Attrs.new.w = 1 }
class Module0; end
p Module0.class_eval { private attr_writer :a }
probe { Module0.new.a = 1 }

# Struct compares its values as Array does: the same object first.
S = Struct.new(:a, :b)
nan = Float::NAN
p S.new(nan, 1) == S.new(nan, 1), S.new(nan, 1).eql?(S.new(nan, 1)), S.new(1, 2) == S.new(1.0, 2), S.new(1, 2).eql?(S.new(1.0, 2))
p S.new(1, 2).private_methods.include?(:__vals)

p ("a".."e").last(2), ("a"..."e").last(9), (:a..:c).last(1), ("a".."e").last(0)
p (2**62 - 2..2**62 + 1).last(2), (2**64..2**64 + 3).last(2), (2**64...2**64 + 1).last(5)
probe { ("a".."e").last(-1) }
probe { (1..3).first(1, 2) }
probe { (..3).first(1, 2) }

p [3.5, 1.5, 2.5].sort { |a, b| b - a }, [2, 1].sort { Float::NAN }
class Float
  alias gt >
  def >(o) = (print "F> "; gt(o))
end
p [3.5, 1.5].sort { |a, b| a - b }

# CRuby's zero? of these is Numeric#zero?, which calls ==; inspect calls inspect of the parts.
class Integer
  alias old_inspect inspect
  def inspect = "<#{old_inspect}>"
end
puts (1/2r).inspect, Complex(1, 2).inspect, (1/2r).to_s, Complex(1, 2).to_s
class Rational; def ==(o) = (puts "Rational#=="; super); end
p 0r.zero?
p Complex(1.5, 0) <=> 1, Complex(1/2r, 0).eql?(1)
