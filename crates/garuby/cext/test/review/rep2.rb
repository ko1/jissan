$LOAD_PATH.unshift ARGV[0]; require "rep2"; R = Rep2
def t(l) = ($stdout.write("#{l}: #{(begin; yield.inspect; rescue Exception => e; "raised #{e.class}: #{e.message}"; end).gsub(/0x\h+/, "0x")}\n"); $stdout.flush)
class P; def greet(*a) = [:P, a]; end
t("define_method + rb_call_super") { Class.new(P) { define_method(:greet, R::Sup.instance_method(:greet)) }.new.greet(1) }
t("include + rb_call_super") { Class.new(P) { include R::Sup }.new.greet(1) }
t("respond_to_missing? + rb_call_super") { Class.new { include R::Rtm }.new.respond_to?(:zork) }
t("respond_to_missing? + method") { Class.new { include R::Rtm }.new.method(:zork) }
class D; define_method(:me, &R.pr); define_method(:greet, &R.pr2); end
t("rb_current_receiver in define_method") { D.new.me.class }
class E < P; define_method(:greet, &R.pr2); end
t("rb_call_super in define_method(rb_proc_new)") { E.new.greet(5) }
t("instance_exec(rb_proc_new)") { "abc".instance_exec(&R.pr) }
l = ->(x) { x }; pr = proc { }
t("rb_block_proc identity") { [R.blk(&l).equal?(l), R.blk(&pr).equal?(pr), R.blk(&l) == l] }
t("rb_iter_break in times") { 1.times { R.bbrk } }
class YT; def go(&b) = b.call(1) { |x| [:blk, x] }; def k = yield(a: 1); end
t("rb_yield_block with a block") { R.yb(YT.new, :go) { |x, &b| b&.call(x) } }
t("rb_yield_block kw") { R.yb(YT.new, :k) { |a: 0| a } }
t("RETURN_SIZED_ENUMERATOR size") { R.ea.size }
t("undef unknown") { R.und(Class.new) }
t("include a Class") { R.inc(Class.new, String) }
t("frozen receiver") { begin; R.frz(:recv); rescue FrozenError; $!.receiver; end }
t("set_errinfo 1") { R.setinfo }
t("modify_expand -1") { R.neg(+"abc") }
t("struct index") { s = Struct.new(:a) { def [](i) = :over }.new(1); R.sget(s, 0) }
t("NUM2CHR string") { R.bignc("abc") }
t("cstr_to_inum 1_2") { [R.c2i("1_2", false), R.c2i("12_345abc", false)] }
t("drop_bytes past the end") { s = +"ab"; [R.drop(s, 9), s] }
module PreA; def push(*a) = (super(:pre); self); def pop = :pre; end; module PreH; def []=(k, v); super("<#{k}>", v); end; def [](k) = :pre; end; module PreS; def <<(x) = super("[#{x}]"); end
class Array; prepend PreA; end; class Hash; prepend PreH; end; class String; prepend PreS; end
t("prepended") { [R.push([], 1), R.pop([1, 2]), R.app(+"a", "b"), R.aset({}, 1, 2).to_a, R.aref({ 1 => 2 }, 1)] }
class A2 < Array; undef_method :push, :pop; end; class H2 < Hash; undef_method :[]=; end
t("undef in a subclass") { [R.push(A2.new, 1).to_a, R.pop(A2.new([1, 2])), R.aset(H2.new, 1, 2).to_a] }
class Array; def pop = :r1; def pop = :r2; def shift = :s; end; class Array; alias pop shift; end
t("redefined twice, aliased") { R.pop([1, 2]) }
class HD < Hash; def default(k = nil) = [:dflt, k]; end
t("Hash#default overridden") { R.aref(HD.new, :x) }
$stdout.flush
t("Integer subclass <=>") { R.anyint <=> 0 }
