$stdout.sync = true; $LOAD_PATH.unshift(ARGV[0]); require "g2"
def t(l)
  r = yield
  puts "#{l}: #{r.inspect}"
rescue Exception => e
  puts "#{l}: raised #{e.class}: #{e.message}"
end
S = Class.new { def initialize(i) = @i = i; def to_str = "conv#{@i}" }
W = ENV["W"]
if W
  case W
  when "argv1" then t(:argv1) { G2.argv(S.new(1)) }
  when "argv9" then t(:argv9) { G2.argv(*9.times.map { S.new(_1) }) }
  when "argvl" then t(:argvl) { G2.argv_local(1, 2) }
  when "argvl9" then t(:argvl9) { G2.argv_local(*(1..12)) }
  when "reg" then t(:reg) { 200.times { G2.reg }; 5.times { GC.start; "x" * 100 }; G2.freed }
  when "arr" then t(:arr) { a = G2.arr(["a", "b"]); GC.start; "x" * 100; GC.start; a.class }
  when "rec"
    t(:rec) { o = Object.new; def o.inspect = "o"
      fa = Fiber.new { G2.rec(o, ->(x) { Fiber.yield; :fa }) }
      fa.resume
      r = G2.rec(Object.new, ->(x) { fa.resume; 1 })
      fa = nil; 40.times { GC.start; Fiber.new { [1] * 50 }.resume }
      20.times.map { G2.rec(o, ->(x) { :body }) }.uniq + [r] }
  when "deep" then t(:deep) { G2.deep(1) }
  end
  puts "end"; exit
end
class Pr; private def priv = :private_called; end
t(:pass) { G2.pass(Pr.new) }
t(:withb) { G2.withb(Pr.new, proc {}) }
t(:withsym) { G2.withsym([1, 2]) }
t(:keep) { G2.keep_sing; 2000.times { o = Object.new; def o.x = 1 }; 3.times { GC.start; "a" * 10 }; 2000.times { o = Object.new; def o.y = 1 }; G2.kept }
class In; def initialize(*a, **k) = @r = [a, k]; attr_reader :r; end
class Go; def initialize = @o = In.allocate; def r = @o.r; end; G2.init(Go)
t(:init_kw) { g = Go.new; g.go(1, k: 2); g.r }
t(:strs) { G2.strs(50).uniq.size }
# shapes: many ivars (slots out of line), handles, ids, dup
class Iv; def fill(n) = n.times { |i| instance_variable_set("@v#{i}", "s#{i}") }; end
t(:ivars) {
  os = 30.times.map { |i| o = Iv.new; id = o.object_id if i.odd?; G2.nothing(o); o.fill(i * 3); [o, id || o.object_id] }
  3.times { GC.start; "a" * 100 }
  ds = os.map { |o, _| [o.dup, o.clone] }
  GC.start; "b" * 10
  os.each_with_index.all? { |(o, id), i| o.object_id == id && ds[i].all? { |d| d.object_id != id && G2.nothing(d).equal?(d) && d.instance_variables.size == i * 3 && d.instance_variables.all? { |v| d.instance_variable_get(v) == "s#{v.to_s[2..]}" } } } }
t(:byid) { h = {}.compare_by_identity; ks = 50.times.map { |i| k = "k"; G2.nothing(k) if i % 3 == 0; h[k] = i; G2.nothing(k) if i % 3 == 1; k }; GC.start; "x"; ks.each_with_index.all? { |k, i| h[k] == i } && ks.map(&:dup).all? { |k| h[k].nil? } }
t(:big) { s = "x" * 10000; G2.nothing(s); a = [1] * 5000; G2.nothing(a); GC.start; "b"; [s.size, a.sum, G2.nothing(s).equal?(s)] }
t(:floats) { f = 1e300; b = 2**100; [G2.nothing(f), G2.nothing(b), G2.nothing(-0.0)] }
t(:alias_name) { class << G2; alias nm name; end; [G2.name, G2.nm] }
puts "done"
