# (2) Methods loaded at their first call, aliased, then overridden by a method that calls the alias (late.rb, pack.rb, ext.rb):
#   class String; alias zz clone; def clone = zz; end; "a".clone
#     actual (garuby 766e19c): SystemStackError   expected: "a"
#   Array#values_at and String#unpack the same; `private :insert`, `remove_method :insert`, `Float.instance_method(:nonzero?).owner` (Numeric) too.
r = nil
class String
  alias zz_clone clone
  def clone = zz_clone
  alias zz_unpack unpack
  def unpack(f) = zz_unpack(f)
  alias_method :zz_insert, :insert
  private :insert
end
class Array
  alias zz_values_at values_at
  def values_at(*a) = zz_values_at(*a)
  private :product
end
1000.times { |i| r = ["a#{i}".clone, "ab".unpack("C*"), [1, 2, 3].values_at(i % 3)] }
p r
begin; [1].product; rescue NoMethodError => e; p e.class; end
p "x".send(:insert, 0, "y"), String.private_method_defined?(:insert), String.instance_method(:zz_unpack).owner
p Array.instance_method(:values_at).owner, Integer.instance_method(:nonzero?).owner, 1.method(:nonzero?).owner, Array.instance_method(:zz_values_at).owner
class Array; remove_method :product; end
p [1].respond_to?(:product, true)
class String; remove_method :insert rescue p $!.class; end
p "z".respond_to?(:insert, true)
class Float; remove_method :nonzero? rescue p $!.class; end
p 1.5.nonzero?
