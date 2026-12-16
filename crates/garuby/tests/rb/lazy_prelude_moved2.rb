# alias_method / alias / undef_method of a core method that is only in the lazily loaded source
class MyHash < Hash
  alias_method :vat, :values_at
  alias cmp compact
end
h = MyHash[1, 2, 3, nil]
p h.vat(1, 3), h.cmp
class NoClamp
  include Comparable
  undef_method :clamp
  undef clamp rescue p $!.class
end
p NoClamp.new.respond_to?(:clamp)
p NoClamp.new.respond_to?(:between?)
class Tal
  include Enumerable
  alias_method :count_all, :tally
  def each; yield 1; yield 1; end
end
p Tal.new.count_all
p Complex(1, 2).respond_to?(:clamp)
begin
  Complex(1, 2).between?(1, 2)
rescue NoMethodError => e
  puts e.message
end
