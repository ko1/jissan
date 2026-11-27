# break in a Proc: it ends the call its block literal was given to while that call runs (a
# block taken as &b and called), else LocalJumpError; in a lambda it leaves the lambda.
def m1; pr = proc { break :b }; pr.call; :after; end
p((m1 rescue [$!.class, $!.message]))
def callit(pr) = pr.call
def m2; pr = proc { break :b }; callit(pr); :after; end
p((m2 rescue [$!.class, $!.message]))
def yl = yield
def m3; pr = proc { break :b }; yl(&pr); :after; end
p((m3 rescue [$!.class, $!.message]))
def mk = proc { break :b }
p((mk.call rescue [$!.class, $!.message]))
l = lambda { break :lb; :no }
p l.call
def ll = [1, 2].each(&lambda { |x| break :lx })
p ll
def m(&b) = b.call
p m { break 5 }
def y = yield
p y { break 6 }
pr = proc { [1, 2].each { |i| break i * 10 } }
p pr.call
def w(&b) = [1, 2].map(&b)
p w { |x| break :early if x == 2; x }
lam = ->(x) { break x * 2 }
p [1, 2].map(&lam)
q = Proc.new { break :pn }
p((q.call rescue $!.class))
class Adapter
  def initialize(block) = @block = block
  def <<(s) = @block.call(s)
end
def read_body(&block)
  a = Adapter.new(block)
  %w[x y z].each { |c| a << c }
  :finished
end
p read_body { |s| break [:broke, s] }
def keep(&b) = b
kept = keep { break :late }
p((kept.call rescue [$!.class, $!.message]))
def mid(&b)
  -> { $r << :before; b.call; $r << :unreachable1 }.call
  $r << :unreachable2
end
$r = []
res = [1].each { |e| mid { break }; $r << :after }
p res, $r
p Class.new { break 42 }
