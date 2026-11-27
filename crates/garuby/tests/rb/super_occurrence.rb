# super from a module that is more than once in the ancestors resumes after the occurrence
# it runs as (CRuby: per-iclass).  From rubyharness t/hand/super_duplicate_module.rb.
module W
  def initialize(*a, **k)
    ($log ||= []) << [:W, a, k]
    super
  end
  def v(x) = [:W, defined?(super) ? super(x + 1) : x]
  def boom = super
end
module M
  prepend W
  def self.included(base) = base.prepend(W)
  def v(x) = [:M, x]
end
class Base
  def initialize(*a, **k) = ($log << [:Base, a, k])
  def boom = raise("boom")
end
class C < Base
  include M
end
p C.ancestors.take(5)
$log = []; C.new(1, k: 2); p $log
p C.new.v(1)

class E < Base; include W; prepend W; end
$log = []; E.new(:e); p $log
p E.new.v(10)

module X; def f = [:X, (super rescue :none)]; end
module Y; include X; def f = [:Y, super]; end
class F; include X; include Y; prepend X; end
p F.ancestors.take(4), F.new.f

begin
  C.new.boom
rescue => e
  p e.backtrace.take(3).map { _1.split(".rb:").last }
end

# super in a block, and defined?(super), at the second occurrence.
module B2; def g(n) = [1].map { [:B2, n, defined?(super) ? super(n + 1) : :end] }.first; end
class G0; def g(n) = [:G0, n]; end
class G < G0; include B2; prepend B2; end
p G.ancestors.take(4), G.new.g(0)
class H; include B2; prepend B2; end
p H.new.g(5)
