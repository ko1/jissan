# === is each class's own (Integer, Float, nil, true, false, Symbol, String), and a `when`, an `in`
# and a `rescue` may call a private one.
def try
  yield
rescue Exception => e
  "#{e.class}: #{e.message}"
end
p [Integer, Float, NilClass, TrueClass, FalseClass, Symbol, String].map { |c| c.instance_method(:===).owner }
def nan(x) = case x when Float::NAN then 1 else 2 end
def two(x) = case x when 1, 2.5, nil, true, false, :a, "a" then :in else :out end
100.times { nan(Float::NAN); [1, 2.5, nil, true, false, :a, "a", 3, []].each { |v| two(v) } }
p nan(Float::NAN), Float::NAN === Float::NAN, 1 === 1r, 2.5 === 5r / 2, 2**64 === 2.0**64, 5 === 5.0
p [1, 1.0, 2.5, nil, true, false, :a, "a", 3, [], 1r].map { |v| two(v) }
class Eq; def ==(o) = o == 1; end
p 1 === Eq.new, 1.0 === Eq.new, 2 === Eq.new, nil === Eq.new, :a === Eq.new
# private
class Priv
  class << self
    private def ===(o) = o == 3 || Exception >= o.class
  end
end
class Err < StandardError; class << self; private def ===(o) = o.message == "mine"; end; end
def pw(x) = case x when Priv then 1 else 2 end
def pi(x) = case x; in Priv then 1; else 2; end
def ps(x) = case x when *[Priv] then 1 else 2 end
def pr(m)
  raise m
rescue Err
  :err
rescue RuntimeError
  :runtime
end
100.times { pw(3); pw(4); pi(3); pi(4); ps(3); pr("mine"); pr("x") }
p pw(3), pw(4), pi(3), pi(4), ps(3), ps(4), pr("mine"), pr("x"), try { Priv === 3 }
# Kernel's redefined: the others keep theirs
module Kernel
  alias old_eqq ===
  def ===(o) = :kernel
end
100.times { two(3); two(:zz) }
p try { 1 === 2 }, try { 1.0 === 2 }, try { nil === 2 }, try { true === 1 }, try { false === 1 }, try { :a === 1 }, try { "a" === 1 }, try { 2**64 === 1 }, try { Object.new === 1 }
p two(3), two(:zz), two([]), nan(1.0)
module Kernel
  alias === old_eqq
end
module Kernel; def ==(o) = true; end
def cls(x) = case x when 1 then 1 when nil then 2 when Integer then 3 else 4 end
100.times { cls(5) }
p cls(Integer), cls(5), Integer == 1, Integer == String, 1 == Integer
module Kernel; remove_method :==; end
p cls(Integer), Module.instance_method(:==).owner
class Module; private :===; end
p((case 1 when Integer then 1 end), try { Integer === 1 })
begin
  raise "x"
rescue RuntimeError
  p 2
end
p((raise "y" rescue 3))
class Module; public :===; end
p Integer === 1, two(1)
begin
  case BasicObject.new when 1 then 1 end
rescue NoMethodError => e
  puts e.backtrace[0][/in .*/]
end
