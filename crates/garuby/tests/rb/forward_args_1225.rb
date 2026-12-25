# Calls that hand arguments on: `m(...)`, `*rest, **opts, &blk` and parts of them (docs/keywords.md): what arrives, in
# which order it is evaluated, that the Hash is the callee's own, and what the anonymous parameters look like.
def all(*a, **k, &b) = [a, k, b&.call]
def pos(*a) = a
def kws(a = :none, k: 0, **o) = [a, k, o]
def one(k: 1) = k
def plain(a, b = 2) = [a, b]
def nokey(*a, **nil) = a
def fwd(...) = all(...)
def fwd1(x, ...) = all(x, 9, ...)
def fwdpos(...) = pos(...)
def fwdkw(...) = kws(...)
def fwdplain(...) = plain(...)
def named(*a, **k, &b) = all(*a, **k, &b)
def lead(x, *a, **k, &b) = all(x, 0, *a, **k, &b)
def anon(*, **, &) = all(*, **, &)
def anon2(*, **) = all(1, *, k: 5, **)
def twice(**) = all(**, **)
def twice2(**k) = all(**k, z: 1, **k)
def both(*a) = all(*a, *a, **{})
def after(*a) = all(*a, 1)

def try(label)
  r = yield
  puts "#{label}: #{r.inspect}"
rescue => e
  puts "#{label}: #{e.class}: #{e.message}"
  puts "  #{e.backtrace.first(3).map { |l| l[/:\d+:in .*/] }.join(" ")}"
end

%i[fwd fwdpos fwdkw fwdplain named anon anon2 twice twice2 both after].each do |m|
  try("#{m} none") { send(m) }
  try("#{m} pos") { send(m, 1) }
  try("#{m} pos3") { send(m, 1, 2, 3) }
  try("#{m} kw") { send(m, k: 1) }
  try("#{m} pos kw") { send(m, 1, k: 2, x: 3) }
  try("#{m} str") { send(m, "s" => 1, k: 2) }
  try("#{m} hash") { send(m, {k: 1}) }
  try("#{m} empty") { send(m, **{}) }
  try("#{m} empty hash") { send(m, {}) }
  try("#{m} blk") { send(m, 1) { :blk } }
end
try("fwd1") { fwd1(1, 2, k: 3) { 4 } }
try("fwd1") { fwd1 }
try("lead") { lead(1, 2, k: 3) { 4 } }

# the Hash is not shared
def change(**o) = (o[:new] = 1; o)
def change_pos(h = nil) = (h&.store(:new, 1); h)
h = {a: 1}
p change(**h), change_pos(**h), h
a = []
a.push(*[1], **h)
a.last[:b] = 2
p a, h
def keep(*, **) = [change(**), change_pos(**), all(*, **)]
p keep(1, a: 1)
def opts(**o) = [change(**o), o, change_pos(**o), o, change_pos(*[], **o).equal?(o)]
p opts(a: 1), opts
p h.frozen?, change(**h.freeze), change_pos(**h).frozen?

# what a Hash carries
i = {}.compare_by_identity
i["a"] = 1
d = Hash.new { 5 }
d[:q] = 1
class Sub < Hash; end
s = Sub.new
s[:w] = 1
def look(**o) = [o, o.class, o.compare_by_identity?, o.default_proc.nil?, o.default]
def look_pos(o = {}) = [o, o.class, o.compare_by_identity?, o.default_proc.nil?, o.default]
def look2(**o) = [look(**o), look_pos(**o), look(*[], **o), look(**o, z: 1)]
def look3(...) = [look(...), look_pos(...)]
[i, d, s, Hash.new(7)].each do |x|
  p look(**x), look_pos(**x), look(*[], **x), look_pos(*[], **x)
  p look2(**x), look3(**x)
end

# nil and conversions
class C
  def initialize(log) = @log = log
  def to_hash = (@log << :to_hash; {c: 1})
  def to_a = (@log << :to_a; [7])
  def to_proc = (@log << :to_proc; -> { :proc })
end
log = []
p all(*C.new(log), **C.new(log), &C.new(log)), log
p all(*nil, **nil, &nil), pos(*nil, **nil), plain(1, **nil)
try("**1") { all(*[], **1) }
try("**1 lone") { all(**1) }
try("**1 pos") { pos(1, **1) }
try("&1") { all(*[], &1) }
class Bad; def to_hash = 1; def to_a = 1; end
try("bad **") { all(*[], **Bad.new) }
try("bad *") { all(1, *Bad.new) }

# order, and changes on the way
def t(l, x) = (l << x; x)
l = []
p all(t(l, 1), *t(l, [2]), k: t(l, 3), **t(l, {z: 4}), &(t(l, 5); nil)), l
a = [1, 2]
p all(*a, k: a.clear), a
a = [1, 2]
p all(0, *a, **(a.clear; {})), a
a = [1, 2]
p all(*a, &(a << 3; nil)), a
a = [1, 2]
p all(0, *a, &(a << 3; nil)), a
x = 1
p all(x, *(x = 2; [x]), k: x), x
o = {k: 1}
p all(*[], **o, &(o[:k] = 2; nil))
class P; def initialize(a, h) = (@a, @h = a, h); def to_proc = (@a << 9; @h[:late] = 1; -> { 1 }); end
a, o = [1], {k: 1}
p all(*a, **o, &P.new(a, o))
a, o = [1], {k: 1}
p pos(0, *a, **o, &P.new(a, o))

# errors
try("one") { one(*[], **{z: 1}) }
try("one pos") { one(*[1], **{k: 1}) }
try("nokey") { nokey(*[1], **{k: 1}) }
try("nokey empty") { nokey(*[1], **{}) }
try("plain") { plain(*[1, 2], **{k: 1}) }
def deep(...) = fwdplain(...)
try("deep") { deep }
try("deep") { deep(1, 2, 3) }
try("missing") { Object.new.zork(*[1], **{k: 1}) }

# builtins, method_missing, Proc, Method, new, define_method, super
class MM; def method_missing(m, *a, **k, &b) = [m, a, k, b&.call]; def respond_to_missing?(*) = true; end
def mm(...) = MM.new.foo(...)
p mm, mm(1), mm(1, k: 2) { 3 }
def call_proc(pr, ...) = pr.call(...)
p call_proc(proc { |a, b = 5, *c, k: 1, **o| [a, b, c, k, o] }, 1, k: 3, z: 4), call_proc(->(a, k: 1) { [a, k] }, 1, k: 3)
p call_proc(method(:all), 1, k: 3), call_proc(method(:fwd), 1, k: 3) { 2 }
def yielder(*a, **k) = yield(*a, **k)
p yielder(1, k: 2) { |*a, **k| [a, k] }, yielder([1, 2]) { |a, b| [a, b] }, yielder(k: 1) { |h| h }, yielder { |*a| a }
class N; attr_reader :v; def initialize(*a, k: 0, **o) = @v = [a, k, o]; def self.make(...) = new(...); end
p N.make.v, N.make(1, k: 2, z: 3).v
S = Struct.new(:a, :b)
K = Struct.new(:a, :b, keyword_init: true)
def st(c, *a, **k) = c.new(*a, **k)
p st(S, 1, 2), st(K, a: 1, b: 2), st(S, a: 1)
def fmt(...) = format(...)
p fmt("%d %s", 1, 2), fmt("%<a>d", a: 1)
def snd(...) = send(...)
p snd(:all, 1, k: 2), snd(:kws, k: 2)
def puts_all(*a, **k) = $stdout.puts(*a, **k)
puts_all 1, 2
puts_all a: 1
class A; def m(*a, k: 0, **o, &b) = [:A, a, k, o, b&.call]; end
class B < A
  def m(*, **, &) = super
end
class E < A
  def m(...) = super(...)
end
class F < A
  def m(x = 1, *r, k: 5, **o) = super
end
class G < A
  def m(*r, **o, &b) = super(0, *r, **o, &b)
end
[B, E, F, G].each { |c| p c.new.m, c.new.m(1), c.new.m(1, k: 2, z: 3) { 4 }, c.new.m({q: 1}) }

# in a block, eval, binding
def blk(...) = [1, 2].map { |x| all(x, ...) }
p blk, blk(:a, k: 1)
def blk2(*, **) = [1].map { all(*, **) } + [lambda { all(**) }.call]
p blk2, blk2(1, z: 1)
def ev(*r, **o) = eval("all(*r, **o)")
p ev, ev(1, k: 2)
def bi(*, **, &) = [binding.local_variables, binding.local_variable_defined?(:a)]
p bi(1, k: 2)
p method(:anon).parameters, method(:fwd).parameters

# ruby2_keywords
class R
  ruby2_keywords def r(*a) = a
  def go(...) = r(...)
  def go2(*a, **k) = r(*a, **k)
  def through(...) = out(*r(...))
  def through2(...) = out(0, *r(...), **{})
  def out(*a, **k) = [a, k]
end
r = R.new
p r.go(1, k: 2), Hash.ruby2_keywords_hash?(r.go(1, k: 2).last), r.go2(k: 1), r.go2, r.through(1, k: 2), r.through(1), r.through({k: 1}), r.through2(1, k: 2)
p anon(*r.r(1, k: 2)), fwd(*r.r(1, k: 2)), named(0, *r.r(k: 2)), pos(*r.r(1, k: 2))

# many, and again and again
big = (1..300).to_a
p all(*big, k: 1)[0].sum, fwd(*big, k: 1)[0].sum, plain(*big.first(2))
2000.times { |n| raise unless fwd(n, k: n) == [[n], {k: n}, nil] && named(n) == [[n], {}, nil] && fwdkw(n, k: 1, z: n) == [n, 1, {z: n}] }
def all(*a, **k) = :again
p fwd(1), named(2), anon
# what the `**rest` beside named keywords is a copy of
def ko(k: 0, **o) = [o, o.class, o.compare_by_identity?, o.default, o.default_proc.nil?]

i = {}.compare_by_identity
i[:k] = 1
s = Sub.new(7)
s[:k] = 1
d = Hash.new { 5 }
d[:k] = 1
[i, s, d].each { |h| p ko(**h); h[:z] = 2; p ko(**h); h.delete(:k); p ko(**h), ko(*[], **h) }
p ko(**Hash.new(7)), ko(**{}.compare_by_identity)
i = Sub.new; i[:k] = 1; p ko(**i)

# `private` looks past what is prepended
class PA; def m = 1; end
PA.prepend(Module.new { def m = [:p, super] })
def pt = (yield rescue [$!.class, $!.message])
p pt { PA.send(:private, :m); 0 }, PA.new.m, PA.private_instance_methods(false)
class PB < PA; end
PB.prepend(Module.new { def m = [:g, super] })
p pt { PB.send(:undef_method, :m); 0 }, pt { PB.send(:private, :m); 0 }, pt { PB.send(:public, :zz) }, pt { PB.send(:private, :to_s); 0 }

# with a block that is no variable the Hash is a new one
i = {z: 1}.compare_by_identity
p look(**i, &nil), look(**i, &(1; nil)), look(*[], **i, &(i[:y] = 2; nil)), i
v = [1]
p all(*v, *v, **i), look(*[], *[], **i), pos(*v, *v, **{}), all(*v, 2, **i, k: 3)
