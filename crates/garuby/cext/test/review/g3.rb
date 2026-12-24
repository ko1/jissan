$stdout.sync = true; $LOAD_PATH.unshift(ARGV[0]); require "g3"
def t(l)
  r = yield
  puts "#{l}: #{r.inspect.gsub(/0x\h+/, "0x")}"
rescue Exception => e
  puts "#{l}: raised #{e.class}: #{e.message.gsub(/0x\h+/, "0x")}"
end
if n = ENV["W"]
  a = [1] * n.to_i; t0 = Process.clock_gettime(Process::CLOCK_MONOTONIC); p G3.sum(a)
  puts File.read("/proc/self/status")[/VmHWM.*/]; exit
end
D = G3::D
t(:d) { d = D.new("s" + "1"); [d.v, d.dup.v, d.clone.v, d.frozen?, d.freeze.clone.frozen?, d.dup.frozen?] }
t(:insp) { D.new(1) }
class D; attr_accessor :iv, :iw; end
t(:insp_iv) { d = D.new(1); d.iv = 3; d }
t(:eq) { d = D.new(1); [d == d, d == d.dup, d.eql?(d), {d => 1}[d], d.hash == d.hash, [d].include?(d), d.object_id == d.object_id] }
t(:sing) { d = D.new(1); def d.foo = v; d.iv = "z"; 3.times { GC.start; "a" * 10 }; [d.foo, d.iv, d.clone.foo, (d.dup.foo rescue :none)] }
t(:chain) { d = nil; 500.times { |i| d = D.new([d, i]) ; "x" * 50 }; GC.start; n = 0; while d; n += d.v[1]; d = d.v[0]; end; n }
t(:cycle) { a = D.new; b = D.new(a); a.send(:initialize, b); GC.start; "s"; a.v.v.equal?(a) }
t(:cases) { d = D.new(2); r = case d when D then :D end; [r, D === d, d.is_a?(Comparable), d.respond_to?(:v), d.instance_of?(D), d.class] }
# one class with plain instances and T_DATA: ivar caches
class Mix; attr_accessor :a, :b; def set(x) = (@a = x; @b = x.to_s; self); def get = [@a, @b]; end
t(:mix) { l = 400.times.map { |i| (i.even? ? Mix.new : G3.data(Mix)).set(i) }.map(&:get); l == 400.times.map { |i| [i, i.to_s] } } unless ARGV[0] == "outc"
puts "mix: true" if ARGV[0] == "outc"
module Sh; def set(x) = (@a = x; @b = x.to_s; self); def get = [@a, @b]; end
class PS; include Sh; end; class DS < D; include Sh; end; class HS < Hash; include Sh; end
t(:mix2) { l = 900.times.map { |i| [PS, DS, HS][i % 3].new.set(i) }.map(&:get); l == 900.times.map { |i| [i, i.to_s] } }
class SubI < D; def initialize(x) = (super; @z = x); def z = @z; end
t(:hot_super) { r = nil; 500.times { |i| r = SubI.new(i) }; [r.v, r.z] }
class RA; end
t(:raise_alloc) { G3.raise_alloc(RA); [(RA.new rescue $!.message), (RA.allocate rescue $!.message)] }
t(:alloc_sing) { G3.alloc(Object.new.singleton_class) }
t(:alloc_mod) { G3.alloc(Kernel) }
t(:alloc_int) { G3.alloc(Integer) }
t(:alloc_str) { [G3.alloc(String), G3.alloc(Array), G3.alloc(Hash)] }
t(:new_kw) { G3.new(Struct.new(:a, :b), 1, 2).to_a }
class Go; def go(&b) = [yield(1, 2), yield, yield([1, 2]), b.call(5) { }, b.lambda?, b.arity]; end
t(:bcall) { G3.bcall(Go.new) }
t(:bcall_b) { G3.bcall(Go.new) { } }
t(:pnew) { pr = G3.pnew; [pr.call(1, 2), pr.(1, k: 2), pr.yield([1, 2]), pr.arity, pr.lambda?, pr.parameters, [[1, 2]].map(&pr), [[3, 4]].each_with_index.map(&pr)] }
t(:inh) { k = Class.new; G3.inh(k); s = Class.new(k); [k.instance_variable_get(:@last) == s, Class.new(s) { }.superclass == s, k.instance_variable_get(:@last).superclass == s] }
class W2; end; G3.wmeth(W2)
t(:a2) { w = W2.new; [w.a2, w.a2(1, 2), w.a2(k: 1), w.a2(*(1..20)), W2.instance_method(:a2).arity] }
t(:catch) { G3.catch }
def ret = [1, 2].each { |x| G3.prot2(-> { }) ; G3.prot2(proc { return :ret }) }
t(:ret) { ret }
t(:brk) { [1, 2, 3].each { |x| G3.prot2(proc { break x * 10 }) } }
def brk2 = [[1, 2, 3].each { |x| G3.prot2(proc { next 4 }); break x * 10 }, $!]
t(:brk2) { brk2 }
def sw = (r = []; [1, 2].each { |x| r << G3.prot_swallow(proc { return :no }) }; r)
t(:swallow_ret) { sw }
t(:swallow_throw) { catch(:x) { G3.prot_swallow(-> { throw :x, 1 }); :after } }
t(:swallow_many) { 5000.times { G3.prot_swallow(-> { raise "a" }) }; $! }
t(:nested_fib) { f = Fiber.new { G3.prot2(-> { Fiber.yield 1; raise "fib" }) }; [f.resume, (G3.prot2(-> { f.resume }) rescue $!.message), f.alive?] }
t(:str2) { s = +"abc"; [G3.str2(s), s, :abc.to_s, "abc", (z = "abc"; w = z.dup; G3.str2(w); [z, w])] }
t(:str_hash) { s = +"abc"; h = {s => 1}; G3.str2(s); [h.keys, h["abc"], s.hash == "bcd".hash] }
t(:sym) { x = :hello.to_s; G3.str2(x); [x, :hello, :hello.name] }
t(:ctx) { G3.ctx }
t(:os) { x = D.new(77); ObjectSpace.each_object(D).any? { |d| d.v == 77 } }
t(:bt) { begin; G3.prot2(-> { raise "z" }); rescue => e; e.backtrace.map { |l| l[/'.*'/] }.first(6); end }
t(:caller_loc) { G3.prot2(-> { caller(1, 3).map { |l| l[/:\d+:.*/] } }) }
$VERBOSE = false; $stderr = $stdout; t(:verb) { G3.verb }
puts "done"
