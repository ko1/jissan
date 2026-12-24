$LOAD_PATH.unshift ARGV[0]; require "adv1"; A = Adv1
$only = ENV["ONLY"]
$skip = (ENV["SKIP"] || "").split("|")
def t(l); return if $only && $only != l.to_s or $skip.include?(l.to_s)
  puts "@@#{l}"; $stdout.flush
  r = yield; puts "#{l}: #{r.inspect}"
rescue Exception => e; puts "#{l}: raised #{e.class}: #{e.message}"; ensure $stdout.flush; end
module Adv1; def self.deep_rb(n) = p_deep(n); end
K = (ENV["REP"] || 1).to_i; SM = ENV["ADV_SMALL"]; S = SM ? 60 : 3000
junk = nil
cb = ->(k) { junk = Array.new(S) { |i| "x#{i}" }; GC.start; k }
K.times do |rep|
5.times do |h|
  t("local#{h}") { A.p_local(h, &cb) }
  t("stackarr#{h}") { A.p_stackarr(h, &cb) }
  t("alloca#{h}") { A.p_alloca(h, SM ? 30 : 700, &cb).then { [_1.size, _1.hash == _1.dup.hash, _1[0], _1[-1], _1.join.sum] } }
  [3, 64, SM ? 200 : 5000].each { |n| t("allocv#{h}/#{n}") { A.p_allocv(h, n, &cb).then { [_1.size, _1[-1], _1.join.sum] } } }
  t("global#{h}") { A.p_global(h, &cb) }
  t("twice#{h}") { A.p_twice(h, &cb) }
  t("malloc#{h}") { A.p_malloc(h, &cb).then { [_1.size, _1[-1], _1.join.sum] } }
  t("hidden#{h}") { A.p_hidden(h, &cb).then { [_1.size, _1[-1], _1.join.sum] } }
  t("structval#{h}") { A.p_structval(h, &cb) }
end
end
t(:deep) { A.p_deep(SM ? 30 : 150).then { [_1.size, _1.last(4), _1.count(true)] } }
HO = A::Holder
t(:holder) { x = HO.new(5, "q"); GC.start; junk = Array.new(S * 3) { "z" * 30 }; GC.start; x.get }
t(:holders) { a = Array.new(S / 10 + 1) { |i| HO.new(i % 7, "n#{i}-") }; 3.times { GC.start; Array.new(S) { "y" * 20 } }; [a.map(&:get).flatten.join.sum, a[-1].get] }
t(:hold_many) { x = HO.new(S * 6, "m"); GC.start; x.get[0].join.sum }
t(:tbl) { x = HO.new(0); (S / 6).times { x.put(_1, "v#{_1}") }; GC.start; Array.new(S) { "y" * 20 }; GC.start; (0...S / 6).map { x.at(_1) }.join.sum }
t(:dup) { x = HO.new(3, "d"); x.instance_variable_set(:@z, 1); y = x.dup; z = x.clone; GC.start; def x.sing = 1; w = x.clone; [y.get, z.get, y.instance_variable_get(:@z), w.sing, (y.sing rescue $!.class), x.freeze.clone.frozen?, x.dup.frozen?] }
class SubH < HO; def initialize(a) = super(a, "sub"); def get = [:sub, super]; end
t(:sub) { [SubH.new(2).get, SubH.allocate.get, SubH.new(1).dup.get] }
t(:alloc) { HO.allocate.get }
t(:badinit) { HO.new }
t(:badinit2) { HO.new("x") }
t(:h2) { x = A::Holder2.new(1, "z"); [x.get, A.x_kind(x), A.x_kind(HO.new(1)), A.x_kind("s"), A.x_kind(A.x_other)] }
t(:h2dup) { A::Holder2.new(1, "z").dup.then { [_1.get, A.x_kind(_1)] } }
t(:wrong) { HO.instance_method(:get).bind_call(A.x_other) }
t(:wrong2) { A.x_getother(HO.new(1)) }
t(:wrong3) { A.x_getother(nil) }
t(:wrong4) { A.x_getother("s") }
t(:wrong5) { A.x_getother(Object.new) }
t(:wrong6) { A.x_getother(A.x_untyped(1)) }
t(:other) { [A.x_getother(A.x_other), A.x_getother(A.x_null)] }
t(:undef_new) { A::Other.new }
t(:undef_alloc) { A::Other.allocate }
t(:undef_sub) { Class.new(A::Other).new }
t(:undef_dup) { A.x_other.dup }
t(:undef_clone) { A.x_other.clone }
t(:data_insp) { A.x_other.inspect.sub(/0x\h+/, "X") }
t(:ivar_data) { x = A.x_other; x.instance_variable_set(:@a, "iv" * 3); GC.start; x.instance_variable_get(:@a) }
t(:untyped) { a = Array.new(50) { A.x_untyped("u#{_1}") }; GC.start; Array.new(S) { "g" * 9 }; a.map { A.x_untyped_get(_1) }.join }
t(:untyped_wrong) { A.x_untyped_get("s") }
t(:marsh) { Marshal.dump(HO.new(1)) }
t(:big_churn) { A.x_churn_data((ENV["CHURN"] || 20000).to_i); GC.start; a, f, m, g = HO.stats; [a - f < 5000, f > 0, m > 0, g] }
t(:cmp) { x = HO.new(1); [x == x, x.eql?(x.dup), { x => 1 }[x], x.hash == x.hash, x.object_id == x.object_id] }
t(:finalizer) { r = []; x = HO.new(1); ObjectSpace.define_finalizer(x, proc { r << 1 }); x = nil; r.size }

# exceptions
def nest(w, re, &b) = A.e_nest(5, w, re, &b)
kinds = {
  ok: ->(w, re) { nest(w, re) { |x| x == :cleanup ? 1 : x + 1 } },
  raise: ->(w, re) { nest(w, re) { |x| x == :cleanup ? 1 : raise(ArgumentError, "a#{x}") } },
  break: ->(w, re) { nest(w, re) { |x| x == :cleanup ? 1 : (break [:broke, x]) } },
  next: ->(w, re) { nest(w, re) { |x| next 9 } },
  throw: ->(w, re) { catch(:tt) { nest(w, re) { |x| x == :cleanup ? 1 : throw(:tt, [:thrown, x]) } } },
  exit: ->(w, re) { begin; nest(w, re) { |x| x == :cleanup ? 1 : exit(3) }; rescue SystemExit; [:exit, $!.status]; end },
  cleanup_break: ->(w, re) { nest(w, re) { |x| x == :cleanup ? (break :cb) : raise("orig") } },
  cleanup_throw: ->(w, re) { catch(:tt) { nest(w, re) { |x| x == :cleanup ? throw(:tt, :ct) : raise("orig") } } },
  cleanup_raise: ->(w, re) { nest(w, re) { |x| x == :cleanup ? raise("clean") : (break 1) } },
  redo: ->(w, re) { n = 0; nest(w, re) { |x| n += 1; redo if n < 4; [n, x] } },
}
def ret(w, re) = (nest(w, re) { |x| return [:returned, x] unless x == :cleanup }; :fell)
kinds[:return] = method(:ret).to_proc
kinds.each { |k, f| 4.times { |w| [true, false].each { |re| t("nest #{k} #{w} #{re}") { r = begin; f.(w, re); rescue Exception; [$!.class, $!.message, $!.cause&.message]; end; [r, A.e_log, $!, A.e_errinfo] } } } }
t(:in_rescue) { begin; raise "outer"; rescue; r = [A.e_errinfo]; r << (nest(0, false) { raise "inner" }); r << $!&.message << A.e_errinfo; A.e_log; r; end }
[ArgumentError, IndexError, StopIteration, TypeError, NotImplementedError].each { |c| [true, false, nil].each { |v| t("rescue2 #{c} #{v.inspect}") { r = begin; A.e_rescue2(v) { raise c, "m" }; rescue Exception; [$!.class, $!.message, $!.cause&.class]; end; [r, A.e_log, $!] } } }
t(:rescue2_break) { [A.e_rescue2(true) { break 4 }, A.e_log] }
t(:rescue2_ok) { [A.e_rescue2(true) { 4 }, A.e_log] }
t(:rescue1) { [A.e_rescue { raise "x" }.message, (A.e_rescue { raise NotImplementedError, "y" } rescue 0), A.e_log] }
t(:rescue1s) { A.e_rescue { raise ScriptError, "z" } }
A.e_log
[0, 1, 2, 3, 50, 200].each { |n| t("deep #{n}") { r = [A.e_deep(n, 1) { |x| x + 1 }, (A.e_deep(n, 1) { raise "d" } rescue $!.message), A.e_deep(n, 1) { break :b }, catch(:q) { A.e_deep(n, 1) { throw :q, :t } }]; [r, A.e_log.size, $!] } }
def dret(n) = A.e_deep(n, 1) { return :ret }
t(:deepret) { [dret(40), dret(3), A.e_log.size] }
t(:throw_ensure) { [catch(:z) { A.e_throw_ensure(:z); 1 }, A.e_log] }
t(:throw_none) { A.e_throw_ensure(:zz) }
t(:throw_none_log) { A.e_log }
t(:catch) { [A.e_catch(:c1) { |x| throw x, 5 }, A.e_catch(:c1) { 6 }, A.e_catch(nil) { |x| throw x, 7 }, A.e_log] }
t(:catch2) { catch(:out) { A.e_catch(:c1) { throw :out, 8 }; 9 } }
t(:block_call) { [A.e_block_call([1, 2], :each, []), A.e_block_call([1, 2, 3, 4], :map, []), A.e_block_call({ a: 1 }, :each, []), A.e_block_call({ a: 1 }, :map, []), A.e_block_call(1, :upto, [2]), A.e_block_call([4, 5], :each_with_index, []), A.e_block_call([4, 5], :inject, [7]), A.e_block_call([[1, 2], [4, 5]], :each, [])] }
t(:block_call2) { o = Object.new; def o.each; yield; yield 1, 2; yield [3, 4]; yield(k: 1); end; A.e_block_call(o, :each, []) }
t(:block_call3) { o = Object.new; def o.each(&b) = [b.arity, b.lambda?, b.parameters, b.call(1), b.(1, 2), b.call([1, 2]), b.yield(7)]; A.e_block_call(o, :each, []) }
t(:block_call_none) { A.e_block_call(1, :nope, []) }
t(:block_nest) { A.e_block_nest }
t(:hash_iter) { h = { 1 => 2, 4 => 5 }; [A.e_block_call(h, :each_pair, []), A.e_block_call(h, :select, []), (h[9] = 1)] }
t(:each_protect) { A.e_each_protect(7) { |i| raise "r#{i}" if i == 1; next 10 if i == 2; i == 5 ? (raise IndexError) : i } }
t(:each_protect_break) { [A.e_each_protect(3) { |i| break 5 if i == 1; i }, $!] }
t(:evs) { [A.evs("1+1"), A.evs("raise 'q'"), A.evs("1 +"), A.evs("throw :nn"), A.evs("exit 4"), A.evs("self.to_s"), A.evs("xx=1; binding.local_variables.include?(:xx)")] }
t(:set_errinfo_bad) { A.e_set_errinfo_bad }
# fibers
t(:fib1) { fs = 6.times.map { |i| Fiber.new { r = nest(i % 4, true) { |x| next 0 if x == :cleanup; Fiber.yield([i, x]); raise "f#{i}" if i.odd?; i } rescue "R:#{$!.message}"; r } }; a = fs.map(&:resume); GC.start; b = [3, 0, 5, 1, 4, 2].map { fs[_1].resume }; [a, b, A.e_log.size] }
t(:fib2) { e = A.enum_for(:e_each, 5); e2 = A.enum_for(:e_each, 3); r = []; loop { r << e.next << e2.next }; [r, e.next] }
t(:fib3) { f = Fiber.new { A.e_deep(30, 1) { |x| Fiber.yield(x); A.e_deep(5, 2) { |y| Fiber.yield(y); raise "deepf" } } }; r = [f.resume]; r << (A.e_deep(10, 3) { raise "main" } rescue $!.message); r << f.resume; r << (A.e_deep(10, 3) { f.resume } rescue $!.message); r << f.alive?; A.e_log; r }
t(:fib_cross) { f = Fiber.new { A.e_each_protect(4) { |i| Fiber.yield(i); raise "x#{i}" if i.even?; i } }; g = Fiber.new { A.e_each_protect(4) { |i| Fiber.yield(-i); raise "y#{i}" if i.odd?; i } }; r = []; 5.times { r << f.resume << g.resume }; r }
t(:fib_raise) { f = Fiber.new { nest(0, true) { Fiber.yield 1 } }; f.resume; r = (f.raise(KeyError, "in") rescue [$!.class, $!.message]); [r, A.e_log] }
t(:fib_break) { f = Fiber.new { A.e_each(3) { |i| Fiber.yield i; break :fb } }; [f.resume, f.resume, f.alive?] }
t(:fib_ext) { e = Enumerator.new { |y| A.e_each(4) { |i| y << i * 2; y.yield i, i } }; [e.next, e.next, e.peek, e.next, e.take(3), e.lazy.map { _1 }.first(3), e.size] }
t(:fib_ext2) { e = A.enum_for(:e_each, 3); e.next; [e.zip(e), e.next, e.with_index.to_a.size, e.rewind.next] }
t(:many) { n = (ENV["MANY"] || 1500).to_i; j = 0; r = A.e_many(n) { j += 1; case j % 4 when 0 then raise "s" when 1 then raise NotImplementedError, "n" when 2 then j else next end }; [r, j, $!] }
rss = -> { File.read("/proc/self/statm").split[1].to_i * 4 / 1024 }
if ENV["LEAK"]
  jumps = -> { 10000.times { |i| A.e_log if i % 50 == 0; nest(0, false) { raise "l" }; nest(0, true) { break 1 }; catch(:u) { nest(3 * (i % 2 == 0 && i % 500 == 0 ? 1 : 0), true) { throw :u } }; A.e_rescue { raise "z" }; ret(0, true) } }
  jumps.(); GC.start; a = rss.(); 2.times { jumps.() }; GC.start; b = rss.(); warn "LEAK jumps #{a} -> #{b} MB"
  fibs = -> { 3000.times { f = Fiber.new { nest(0, true) { Fiber.yield 1 } }; f.resume; A.e_log } }
  fibs.(); GC.start; a = rss.(); 2.times { fibs.() }; GC.start; b = rss.(); warn "LEAK fibers dropped #{a} -> #{b} MB"
  A.x_churn_data(1_000_000); GC.start; a = rss.(); A.x_churn_data(1_000_000); GC.start; b = rss.(); warn "LEAK data #{a} -> #{b} MB #{HO.stats.inspect}"
end
puts "done"
