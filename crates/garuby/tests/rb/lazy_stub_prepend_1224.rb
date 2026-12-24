# (1) Methods loaded at their first call (late.rb, pack.rb, set.rb, lazy.rb) can be aliased, prepended, made private, removed, as any method.
#   class String; alias zz clone; def clone = zz; end; "a".clone
#     actual (garuby 766e19c): SystemStackError (the stub sent its own name again)   expected: "a"
#   a prepended module's `clone`, `values_at`, `zip`, `unpack`, ...: actual called twice on the first call, expected once
#   `private :insert` (String#insert, loaded with ext.rb): actual NameError, expected: no error
class En; include Enumerable; def each; yield 1; yield 2; end; end
module Counter
  $n = 0
  %i[clone values_at product zip sum unpack unpack1 nonzero? to_set lazy].each { |m| define_method(m) { |*a, &b| $n += 1; super(*a, &b) } }
end
[String, Array, En, Integer].each { |c| c.prepend(Counter) }
r = []
r << "a".clone << [1, 2, 3].values_at(0, 2) << [1, 2].product([3]) << En.new.zip([3, 4]) << En.new.sum << "ab".unpack("C*") << "ab".unpack1("C") << 5.nonzero? << En.new.to_set << En.new.lazy.map { _1 * 2 }.to_a
p r, $n
