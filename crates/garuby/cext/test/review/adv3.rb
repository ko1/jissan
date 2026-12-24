$LOAD_PATH.unshift ARGV[0]; require "adv3"; X = Adv3; K = X::K
$only = ENV["ONLY"]; $skip = (ENV["SKIP"] || "").split("|")
def t(l); return if $only && $only != l.to_s or $skip.include?(l.to_s)
  puts "@@#{l}"; $stdout.flush
  r = yield; puts "#{l}: #{r.inspect}"
rescue Exception => e; puts "#{l}: raised #{e.class}: #{e.message}"; ensure $stdout.flush; end
def e; yield; rescue Exception => x; [x.class, x.message]; end
k = K.new
16.times { |n| t("arity #{n}") { a = Array.new(n) { |i| i.odd? ? "a#{i}" : i }; [k.send("f#{n}", *a), e { k.send("f#{n}", *a, 1) }, (e { k.send("f#{n}", *a[1..]) } if n > 0), k.method("f#{n}").arity, k.method("f#{n}").parameters, k.method("f#{n}").unbind.bind_call(K.new, *a) == (n == 0 ? [0] : a), n > 0 ? k.method("f#{n}").to_proc.call(*a).size : 0, k.public_send("f#{n}", *a).size] } }
t(:arity_kw) { [k.f1(a: 1), k.f2(1, "b" => 2), e { k.f0(a: 1) }, k.f1(**{ z: 1 }), e { k.f1(**{}) }, k.fm1(1, k: 2), k.fm1(**{}), k.fm2(1, k: 2)] }
t(:fm) { a = [1, 2]; [k.fm1, k.fm1(*a), k.fm2(*a), a, k.fm2, k.method(:fm1).arity, k.method(:fm2).arity, k.method(:fm2).parameters, k.fm1(*(1..300)).size] }
t(:argv_write) { a = [5, 6]; x, y = 7, 8; [k.writes_argv(*a), a, k.writes_argv(x, y), x, y] }
def kargv(k, x, y) = [k.writes_argv(x, y), x, y, [k.writes_argv(1, 2, 3), x + y]]
t(:argv_write2) { 50.times.map { kargv(k, 10, 20) }.uniq }
t(:ops) { [k == 5, k != 5, k[1, 2], (k[3] = 4), k + 1, !k, -k, (k.at = 9), k.q?] }
t(:vis) { [e { k.prot }, e { k.priv }, k.send(:priv), k.respond_to?(:priv), k.respond_to?(:priv, true), k.respond_to?(:prot), K.public_method_defined?(:prot), K.private_instance_methods(false), K.protected_instance_methods(false), e { k.public_send(:prot) }, Class.new(K) { def z(o) = o.prot; def w = priv }.new.then { [_1.z(k), _1.w] }] }
t(:gfunc) { [adv3_global(1), e { 5.adv3_global(1) }, Object.private_method_defined?(:adv3_global), Kernel.respond_to?(:adv3_global), e { adv3_global }] }
t(:mfunc) { [X::Mod.mf(1), e { Object.new.extend(X::Mod).mf(1) }, X::Mod.instance_method(:mf).owner] }
t(:meths) { m = k.method(:add); [m.owner, m.name, m.receiver.equal?(k), m == k.method(:add), m.eql?(k.method(:add)), K.instance_method(:add) == K.instance_method(:add), m.source_location, K.instance_methods(false).size, k.method(:thisf2).name, k.method(:thisf2).original_name, k.method(:thisf) == k.method(:thisf2)] }
t(:thisf) { [k.thisf, k.thisf2] }
t(:meth_misc) { m = k.method(:add); [m.curry.(4), (m >> m).(1), (m << m).(1), [1, 2].map(&m), m.to_proc.lambda?, m.unbind.bind(K.new).call(9), e { m.unbind.bind("s") }, m === 4, m.inspect.sub(/0x\h+/, "")] }
t(:define_method) { c = Class.new { define_method(:pa, K.instance_method(:add)) } rescue $!.class; d = Class.new(K) { define_method(:pa, K.instance_method(:add)); alias_method :pb, :add; alias pc fm1 }; o = d.new; [c, o.pa(1), o.pb(2), o.pc(1, 2), d.instance_method(:pa).owner == d, d.instance_method(:pb).name, d.instance_method(:pa).arity, e { o.pa }] }
t(:mod_transplant) { d = Class.new { def greet(*a, **k, &b) = [a, k, b&.call]; define_method(:mm, X::Mod.instance_method(:mf)); public :mm }; d.new.mm(3) }
B0 = Class.new { def greet(*a, **k, &b) = [:base, a, k, b&.call]; def greet0(*a) = [:b0, a]; def greet2(x) = [:b2, x]; def greetp = raise(KeyError) }
t(:super) { c = Class.new(B0) { include X::Mod }; o = c.new; [o.greet, o.greet(1, "x"), o.greet(1, z: 2), o.greet { :blk }, o.greet0, o.greet2(4), e { o.greet2 }, o.greetp] }
t(:super_prepend) { c = Class.new(B0) { prepend X::Mod; def greet(*a) = [:own, a, super] }; c.new.greet(7) }
t(:super_none) { c = Class.new { include X::Mod }; [e { c.new.greet(1) }.then { [_1[0], _1[1].sub(/#<.*>/, "O")] }, c.new.greetp] }
t(:super_chain) { c = Class.new(B0); X.defon(c, "greet"); d = Class.new(c); X.defon(d, "greet"); f = Class.new(d) { def greet(*) = [:ruby, super] }; [d.new.greet(1), f.new.greet(2)] }
t(:super_alias) { c = Class.new(B0) { def g2(*a) = [:g2, a] }; d = Class.new(c); X.defon(d, "greet"); d.class_eval { alias_method :g2, :greet; alias_method :nog, :greet }; [d.new.g2(1), d.new.nog(1)] }
t(:super_sing) { o = B0.new; X.defon(o.singleton_class, "greet"); [o.greet(1), o.method(:greet).unbind.bind_call(o, 2), o.method(:greet).super_method.call(3)] }
t(:super_bind) { c = Class.new(B0) { include X::Mod }; [X::Mod.instance_method(:greet).bind_call(c.new, 5), c.new.method(:greet).to_proc.(6), c.new.method(:greet).super_method&.owner == B0] }
t(:super_instmeth) { c = Class.new(B0) { define_method(:greet, X::Mod.instance_method(:greet)) }; c.new.greet(1) }
t(:mm) { c = Class.new { include X::MM }; o = c.new; [o.known(1), o.respond_to?(:known), o.respond_to?(:unk), e { o.unk }.then { [_1[0], _1[1].sub(/#<.*>/, "O")] }, o.method(:known).call(3), X.check_fc(o, :known, 1), X.check_fc(o, :unk)] }
FMT = ["0", "1", "2", "01", "02", "11", "12", "21", "*", "1*", "01*", "11*", "*1", "1*1", "11*1", "02*", "*2", "011", "101", "111", "121", "0:", "1:", "01:", "*:", "1*1:", "0&", "1&", "*&", "11:&", "1*:&", "11*1:&"]
FMT.each { |f| t("scan #{f}") { (0..5).map { |n| a = (1..n).to_a; [e { X.scan(f, *a) }, e { X.scan(f, *a, k: 1) }, e { X.scan(f, *a, { "h" => 1 }) }, e { X.scan(f, *a, **{}) { 1 } }] } } }
["0:", "1:", "01:", "*:", "1", "01"].each { |f| t("scankw #{f}") { [0, 1, 3].map { |fl| [[], [1], [{ a: 1 }], [1, { a: 1 }], [1, {}], [nil], [1, nil], [{ "s" => 1, a: 2 }]].map { |a| next if fl == 1 && !a[-1].is_a?(Hash); e { X.scan_kw(fl, f, *a) } } } } }
%i[s0 s1 s02 s11 sst s1st s011 s111 sst1 s11st1 sk s1k s01k s1stkb s02b sb s12].each { |f| t("lit #{f}") { (0..5).map { |n| a = (1..n).to_a; [e { X.send(f, *a) }, e { X.send(f, *a, k: 1) }, e { X.send(f, *a, { h: 1 }) }, e { X.send(f, *a) { 1 } }, e { X.send(f, *a, nil) }] } } }
t(:kwgiven) { h = { a: 1 }; [X.kw_given(1), X.kw_given(a: 1), X.kw_given(h), X.kw_given(**h), X.kw_given(**{}), X.kw_given({}), X.kw_given(1, "s" => 2) {}, X.method(:kw_given).call(b: 1), X.send(:kw_given, b: 1), X.public_send(:kw_given, *[1], **h), h] }
t(:getkw) { [[2, 0, { a: 1, b: 2 }], [1, 1, { a: 1 }], [1, 1, { a: 1, z: 2 }], [2, 0, {}], [2, 0, { a: 1 }], [1, 2, { a: 1, c: 3 }], [0, 2, {}], [0, 2, { "a" => 1 }], [1, -1, { a: 1, z: 2 }], [1, -2, { a: 1, b: 5, z: 2 }], [0, 4, { d: nil, a: false }], [1, 0, { a: 1, x: 1, y: 2 }]].map { |r, o, h| hh = h.dup; [e { X.getkw(r, o, **h) }, h == hh] } }
KT = Class.new { def m(*a, **k, &b) = [a, k, b&.call]; def o(a, b = 2) = [a, b]; def kk(x:) = x; def r(h) = h; private def pv = :pv; protected def pt = :pt }.new
t(:callkw) { h = { x: 1 }; [X.call_kw(KT, :m, 0, h), X.call_kw(KT, :m, 1, h), X.call_kw(KT, :m, 1, 5, {}), e { X.call_kw(KT, :kk, 0, h) }, X.call_kw(KT, :kk, 1, h), X.call_kw(KT, :r, 1, h), e { X.call_kw(KT, :r, 1, {}) }, X.call_kw(KT, :o, 1, h), X.call_kw(X, :kw_given, 1, h), e { X.call_kw(KT, :m, 1, 5) }, h.frozen?, h] }
t(:callkw_dup) { h = { x: 1 }; o = Class.new { def m(**k) = k.tap { k[:new] = 1 } }.new; [X.call_kw(o, :m, 1, h), h] }
t(:callblk) { [X.call_blk(KT, :m, proc { :pb }, 1), X.call_blk(KT, :m, nil, 1), X.call_blk([3, 1, 2], :sort_by, ->(x) { -x }), X.call_blk([1], :map, :to_s.to_proc)] }
t(:callpub) { [e { X.call_pub(KT, :pv) }.first, e { X.call_pub(KT, :pt) }.first, X.call_priv(KT, :pv), X.call_priv(KT, :pt), e { X.call_priv(KT, :zz) }.first, X.call_pass([1, 2], :map) { _1 + 1 }, X.call_pass([1, 2], :map).class, X.check_fc(KT, :pv), X.check_fc(KT, :zz), e { X.check_fc(KT, :r) }] }
t(:fmany) { X.fcall_many([0]) }
t(:enum) { a = k.each_e(1, 2, "z"); b = k.each_s(4, 5); [a.class, a.size, a.next, a.to_a, a.map { _1 }, a.with_index(1).to_a, b.size, b.to_a.size, b.inspect.sub(/0x\h+/, ""), k.each_e(1, 2) { _1 * 2 }, X.enumz([7, 8]).to_a, a.rewind.next, (a.next; a.next; e { a.next })] }
t(:enum_kw) { x = k.each_e(1, z: 2); [x.to_a, x.size] }
t(:yv) { [X.yv(1, 2) { |a| a }, X.yv(1, 2) { |a, b, c| [a, b, c] }, X.yv { |a| a }, X.yv([1, 2]) { |a, b| [a, b] }, X.yv([1, 2], 3) { |(a, b), c| [a, b, c] }, X.yv(1, &->(a) { a }), e { X.yv(1, 2, &->(a) { a }) }, e { X.yv([1, 2], &->(a, b) { [a, b] }) }, X.yv(3, &:succ), X.yv(5, &k.method(:add)), e { X.yv(1) }, X.yv({ a: 1 }) { |a: 0| a }, X.yk(1, { a: 1 }) { |x, a: 0| [x, a] }, X.yk({ a: 1 }) { |x| x }, X.yv(1, 2) { |*a| a }, X.yv(1, 2) { _1 }, X.yv(1, 2) { [_1, _2] }, X.yv(1, 2) { it }] }
t(:blockp) { pr = X.blockp { |x| x }; l = ->(x) { x }; [pr.(1), pr.lambda?, X.blockp(&l).equal?(l), e { X.blockp }] }
t(:ruby_undef) { c = Class.new(K); X.und(c, :add); X.undm(c, "f0"); [e { c.new.add(1) }.first, e { c.new.f0 }.first, k.add(1), c.new.respond_to?(:add), c.method_defined?(:f0), e { X.und(c, :nono) }.then { [_1[0], _1[1].sub(/#<.*>/, "C")] }] }
t(:ali) { c = Class.new(K); X.ali(c, "aa", "add"); c.class_eval { def add(x) = :new }; [c.new.aa(1), c.new.add(1), e { X.ali(c, "x", "nono") }.first] }
t(:attr) { c = Class.new; X.attr(c, true, false); d = Class.new; X.attr(d, false, true); o = d.new; o.at = 5; [c.new.at, e { c.new.at = 1 }.first, e { o.at }.first, o.instance_variables, c.instance_methods(false)] }
t(:defbad) { e { X.defbad(Class.new) } }
t(:frozen_class) { e { X.evil(Class.new.freeze) }.then { [_1[0], _1[1].gsub(/#<.*>/, "C")] } }
t(:defmany) { c = X.defmany(Class.new, ENV["ADV_SMALL"] ? 60 : 6000); o = c.new; [o.many0(1, 2), (ENV["ADV_SMALL"] ? o.many59(3) : o.many5999(3)), e { o.many1 }, c.instance_methods(false).size] }
t(:method_added) { log = []; c = Class.new; c.define_singleton_method(:method_added) { log << _1 }; X.defon(c, "zed"); X.ali(c, "zed2", "zed"); X.und(c, :zed); log }
t(:raiser) { [e { k.raiser }, e { k.raiser(KeyError) }, e { k.raiser("x") }.first, e { k.raiser(Class) }.first] }
t(:raiser_line) { begin; k.raiser; rescue; $!.backtrace.first(2).map { _1.sub(/^.*?adv3/, "adv3") }; end }
t(:raiser_class) { c = Class.new(StandardError) { def initialize(m) = super("wrapped #{m}") }; [e { k.raiser(c) }.last, e { k.raiser(Class.new(StandardError) { def initialize = super("none") }) }.first] }
t(:newinst) { [X.newinst(String, "a"), X.newinst(Struct.new(:a, :b), 1, 2).to_a, e { X.newinst(K, 1) }, X.newinst(Class.new { def initialize(*a, &b) = @a = [a, b]; attr_reader :a }, 1).a, X.newinst(Array, 2, 7), X.newinst(Hash).class, X.newinst(Object).class, e { X.newinst(Integer) }] }
t(:bcall) { [X.bcall_args([1, 2], :each_slice, 2), X.bcall_args([3, 4], :map), X.bcall_args({ a: 1 }, :map), X.bcall_args([1, 2, 3], :each_with_object, []), X.bcall_args([5], :instance_eval), X.bcall_args(Object, :instance_exec, 1, 2)] }
t(:bcall_null) { def (o = Object.new).mb = block_given? ; [X.bcall_null(o, :mb), X.bcall_null([1], :map).class] }
# hot, then redefined
def hot(o, n) = (s = 0; i = 0; while i < n; s += o.add(i); i += 1; end; s)
t(:hot) { [hot(k, 500), hot(k, 3), hot(Class.new(K).new, 50)] }
t(:hot_redef) { c = Class.new(K); o = c.new; r = [hot(o, 100)]; c.class_eval { def add(x) = 1 }; r << hot(o, 100); X.undm(c, "add"); r << (e { hot(o, 100) }.first); c.class_eval { remove_method(:add) rescue 0; define_method(:add, K.instance_method(:add)) }; r << hot(o, 100); c.prepend(Module.new { def add(x) = super + 1 }); r << hot(o, 100); o.define_singleton_method(:add) { |x| 0 }; r << hot(o, 100); r }
def hot2(o, n) = (r = []; i = 0; while i < n; r << (begin; o.f2(i, "s"); rescue ArgumentError; :ae; end) << o.fm1(*[i] * (i % 4)) << o.fm1(i, k: i) << (o.each_e(i, i + 1) { |x| break x if i % 7 == 0; next 5 if i % 5 == 0; x }); i += 1; end; r)
t(:hot_mix) { r = hot2(k, 60); [r.size, r.last(4), r.hash == hot2(k, 60).hash] }
def hot3(o, n) = (i = 0; c = 0; while i < n; begin; o.raiser if i % 3 == 0; o.f1; rescue ArgumentError; c += 1; rescue RuntimeError; c += 100; end; i += 1; end; c)
t(:hot_raise) { hot3(k, 90) }
def hot4(a, n) = (r = 0; n.times { |i| a.each { |o| r += o.greet(i)[1][1][0] } }; r)
t(:hot_super) { c = Class.new(B0) { include X::Mod }; d = Class.new(B0) { include X::Mod; def z = 1 }; hot4([c.new, d.new, Class.new(c).new], 60) }
def hot5(k, n) = (t = 0; n.times { |i| v = i * 1.5; t += k.add(v); t += k.add(2**70 + i) % 1000 }; t)
t(:hot_float) { hot5(k, 60) }
Integer.class_eval { alias_method :c_add, :+ }
X.defon(Array, "first") rescue 0
t(:redef_builtin) { c = Class.new(Array) { }; X.defon(c, "size"); o = c.new([1, 2]); 40.times.map { o.size }.uniq }
t(:remove_hot) { c = Class.new(B0); X.defon(c, "greet"); o = c.new; r = 40.times.map { o.greet(1) }.uniq; c.send(:remove_method, :greet); [r, o.greet(1)] }
puts "done"
