$stdout.sync = true; $LOAD_PATH.unshift(ARGV[0]); require "rv"
def t(l) = puts("#{l}: #{yield.inspect}")
def t(l)
  r = yield
  puts "#{l}: #{r.inspect}"
rescue Exception => e
  puts "#{l}: raised #{e.class}: #{e.message}"
end
t(:rec_fiber) { o = Object.new; def o.inspect = "o"; r = nil
  f = Fiber.new { RV.rec(o, ->(x) { Fiber.yield :in; :fiber_done }) }
  f.resume
  RV.rec(o, ->(x) { :body }) }
t(:iter_break2) { c = RV::Coll.new; c.instance_variable_set(:@a, [1, 2, 3, 4]); RV.find2(c) }
t(:iter_break1) { RV.find2([1, 2, 3, 4]) }
class UA; def initialize = nil; end
t(:undef_alloc_new) { RV.undef_alloc(UA).new }
t(:undef_alloc_allocate) { UA.allocate }
class UB; end; $ub = UB.new; RV.undef_alloc(UB)
t(:undef_alloc_dup) { $ub.dup }
class BA; end
t(:bad_alloc) { RV.bad_alloc(BA).new }
t(:bad_alloc_allocate) { BA.allocate }
class DA; def initialize(*a, **k, &b) = @i = [a, k, b&.call]; attr_reader :i; end
def mk(n) = n.times.map { |i| DA.new(i, k: i) { i } }.last
mk(300) if true
t(:hot_then_alloc) { RV.def_alloc(DA); o = mk(300); [RV.get(o), RV.get(o), o.i] }
t(:hot_dup) { o = DA.new(1); RV.get(o); d = o.dup; [RV.get(d), d.i] }
t(:hot_clone) { o = DA.new(1).freeze; d = o.clone; [RV.get(d), d.i, d.frozen?] }
class SubDA < DA; end
t(:sub) { [RV.get(SubDA.new(3)), SubDA.new(4).i, RV.get(SubDA.allocate)] }
t(:dupclass) { RV.get(DA.dup.new(3)) }
class WR; end
t(:wrap_default) { o = RV.wrap(WR); [RV.get(o), (WR.new; :new_ok)] }
t(:wrap_default_dup) { RV.wrap(WR).dup.class }
t(:marshal) { Marshal.dump(DA.new(1)) }
t(:resize_same_frozen) { RV.resize("abc".freeze, 3) }
t(:resize_frozen) { RV.resize("abc".freeze, 2) }
t(:resize) { [RV.resize(+"abc", 2), RV.resize(+"abc", 5).bytesize] }
t(:expand_neg) { RV.expand(+"abc", -1) }
t(:expand_frozen) { RV.expand("abc".freeze, 1) }
t(:setlen) { RV.setlen(+"abcdef", 2) }
t(:lock) { RV.lock(+"abc") }
class MyS < String; def <<(x) = super("<#{x}>"); def +(x) = "over"; def [](*a) = "over"; def concat(*x) = "over"; end
t(:str_append) { RV.append(MyS.new("a"), "b") }
t(:str_plus) { RV.plus(MyS.new("a"), "b") }
t(:str_substr) { RV.substr(MyS.new("abc"), 0, 2).to_s }
class MyH < Hash; def [](k) = "over"; def []=(k, v); super(k.to_s, v); end; def delete(k) = "over"; def fetch(*a) = "over"; def clear = "over"; def key?(k) = false; end
t(:hash_aset) { h = MyH.new; RV.aset(h, :a, 1); h.keys }
t(:hash_aref) { h = MyH.new; h.store(:a, 5); RV.aref(h, :a) }
t(:hash_lookup) { h = MyH.new; h.store(:a, 5); RV.lookup(h, :a) }
t(:hash_delete) { h = MyH.new; h.store(:a, 5); [RV.hdel(h, :a), h.size] }
t(:hash_clear) { h = MyH.new; h.store(:a, 5); RV.hclear(h); h.size }
class MyA < Array; def []=(*a); raise "over"; end; def pop(*) = "over"; end
t(:ary_store) { RV.ary_store(MyA.new([1]), 3, 9).to_a }
t(:ary_pop) { RV.ary_pop(MyA.new([1])) }
t(:ary_store_neg) { RV.ary_store([1, 2], -5, 1) }
t(:fmt) { RV.fmt("héllo") }
t(:long_nil) { RV.long(nil) }
t(:long_nan) { RV.long(Float::NAN) }
t(:long_inf) { RV.long(Float::INFINITY) }
t(:long_1e20) { RV.long(1e20) }
t(:ulong_neg) { [RV.ulong(-1), RV.ulong(-2**63)] }
t(:ulong_neg2) { RV.ulong(-2**63 - 1) }
t(:ulong_nil) { RV.ulong(nil) }
t(:uint) { [RV.uint(-1), RV.uint(2**32 - 1)] }
t(:uint_big) { RV.uint(2**32) }
t(:uint_neg) { RV.uint(-2**31 - 1) }
t(:dbl_nil) { RV.dbl(nil) }
t(:dbl_true) { RV.dbl(true) }
t(:dbl_str) { RV.dbl("1") }
t(:dbl_obj) { RV.dbl(Object.new) rescue $!.message.sub(/0x\h+/, "") }
t(:dbl_rat) { RV.dbl(3r/4) }
t(:kwnull) { RV.kwnull({a: 1}) }
t(:kwnull_unknown) { RV.kwnull({a: 1, b: 2}) }
t(:pack) { [RV.pack(-2**64), RV.pack(-2**63), RV.pack(2**63), RV.pack(2**64), RV.pack(-1), RV.pack(0), RV.pack(-2**64 - 1)] }
t(:state) { [RV.state(-> { 1 }), RV.state(-> { raise "x" }), RV.state(-> { exit 3 }), RV.state(proc { throw :nope })] }
t(:state_throw) { catch(:a) { RV.state(-> { throw :a, 1 }) } }
t(:prot_jump_break) { [1, 2].each { |x| RV.prot_jump(proc { }, -> {}); RV.ensure2(-> { raise IndexError, "a" }, -> { raise KeyError, "b" }) } }
t(:ensure_cause) { begin; RV.ensure2(-> { raise IndexError, "a" }, -> { raise KeyError, "b" }); rescue => e; [e, e.cause]; end }
t(:rescue_errinfo) { RV.rescue(-> { raise "r" }, ->(e) { [$!.equal?(e), RV.errinfo.equal?(e)] }) }
t(:errinfo_after) { RV.rescue(-> { raise "r" }, ->(e) { 1 }); [$!, RV.errinfo] }
t(:rescue_cause) { begin; RV.rescue(-> { raise "r" }, ->(e) { raise "s" }); rescue => e; [e, e.cause]; end }
t(:rescue_stack) { d = 0; f = -> { d += 1; f.() }; RV.rescue(-> { f.() }, ->(e) { 1 }) }
t(:state_stack) { f = -> { f.() }; RV.state(f) }
t(:exc_raise_bt) { e = (raise "z" rescue $!); b = e.backtrace; begin; RV.exc_raise(e); rescue => x; [x.equal?(e), x.backtrace == b]; end }
t(:exc_raise_non) { RV.exc_raise(1) }
class P0; def hi(*a, **k, &b) = [a, k, b&.call]; def al = 1; end
class P1 < P0; end
RV.defsuper(P1, :hi); class P1; alias al2 hi; end
t(:super_kw) { [P1.new.hi(1, k: 2) { 3 }, P1.new.hi({a: 1}), P1.new.hi(**{})] }
t(:super_alias) { P1.new.al2(1) }
t(:super_hot) { r = nil; 300.times { |i| r = P1.new.hi(i, k: i) }; r }
module Mx; end; RV.defsuper(Mx, :hi); class P2 < P0; include Mx; end; class P3 < P0; prepend Mx; def hi(*) = :own; end
t(:super_mod) { [P2.new.hi(1), P3.new.hi(1)] }
t(:super_send) { [P1.new.send(:hi, 1), P1.new.method(:hi).call(2), P1.new.public_send(:hi, k: 1), [1].each_with_object(P1.new).map { |i, o| o.hi(i) }] }
t(:kwgiven) { h = {}; [RV.kwgiven(a: 1), RV.kwgiven({a: 1}), RV.kwgiven(**h), RV.kwgiven(1, **h), RV.send(:kwgiven, a: 1), RV.method(:kwgiven).to_proc.call(1, a: 1)] }
t(:idx) { [RV.idx(-1), RV.idx(-3), RV.idx(5)] }
t(:hidden_ivar) { RV.num2int_ivar(Object.new) }
t(:hforeach_add) { RV.hforeach({a: 1}, ->(k, v) { {}; }) ; h = {a: 1}; RV.hforeach(h, ->(k, v) { h[:new] = 1 }) }
t(:hforeach_del) { h = {a: 1, b: 2, c: 3}; r = []; RV.hforeach(h, ->(k, v) { r << k; h.delete(:b) }); [h, r] }
t(:hforeach_ret) { def q(h) = RV.hforeach(h, ->(k, v) { return 1 }); h = {a: 1}; RV.hforeach(h, proc { |k, v| break }) rescue p $!; h[:z] = 1; h }
puts "done"
