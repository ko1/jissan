# Drives core_test.c: what the core does with methods that a C extension defined.
$LOAD_PATH.unshift(ARGV[0])
require "cext_core_test"

def t(label)
  puts "#{label}: #{yield.inspect}"
rescue Exception => e
  puts "#{label}: raised #{e.class}: #{e.message}"
end
def k(n) = CKey.new(n)

t(:hash_key) { h = { k(1) => :a, k(4) => :b }; [h[k(1)], h[k(4)], h[k(7)], h.key?(k(4)), h.delete(k(1)), h.size] }
t(:uniq) { [[k(1), k(1), k(2)].uniq, [k(1), k(2)] & [k(2)], [k(1), k(2)] - [k(1)], [k(1)] | [k(1)], [k(3), k(3)].tally.values] }
t(:nested_key) { { [k(1), 2] => 3 }[[k(1), 2]] }
t(:set) { require "set"; Set.new([k(1), k(1)]).size }
t(:struct_key) { s = Struct.new(:a); { s.new(k(5)) => 1 }[s.new(k(5))] }
t(:compare) { [k(1) < k(2), k(1) == k(1), k(1).clamp(k(2), k(3)), [k(3), k(1), k(2)].sort, [k(3), k(1)].min, k(2).between?(k(1), k(3))] }
t(:enum) { [k(4).map { |x| x * 2 }, k(4).to_a, k(3).include?(2), k(5).each_slice(2).to_a, k(3).sum, k(0).first] }
t(:to_s) { "#{k(1)} " + [k(2), nil, 3].join("-") + k(9) }
t(:to_str) { ["key1" == k(1), "a" + k(1), File.join("d", k(2)), "xkey3".sub(k(3), "!")] }
t(:to_proc) { [1, 2].map(&k(1)) }
t(:to_ary) { a, b = CPair.new(7); c = nil; [CPair.new(8)].each { |x, y| c = [x, y] }; [a, b, c, [[CPair.new(1)], 2].flatten.size] }
t(:no_to_ary) { a, b = k(7); [a, b, [k(1)].flatten.size] }
t(:coerce) { [10 + k(5), 2.0 * k(3), 10 - k(1)] }
t(:missing) { [k(1).anything, k(1).other(1, 2), k(1).respond_to?(:ghost), k(1).respond_to?(:nope), (defined?(k(1).ghost)), (defined?(k(1).nope))] }
t(:method_of_missing) { k(1).method(:ghost).call(3) }
t(:const_missing) { [CCore::Nope, CCore.const_get(:Zip)] }
t(:dup) { [k(1).dup, k(1).clone, k(1).dup.dup.n, k(1).freeze.clone.frozen?, k(1).freeze.dup.frozen?] }
t(:sub) { c = Class.new(CKey) { def hash = 1; def initialize(a, b) = super(a + b) }; [c.new(1, 2), { c.new(1, 1) => 5 }[c.new(0, 2)]] }
t(:writer) { w = CWriter.new; $stdout = w; begin; puts "a", 1; print "b"; ensure; $stdout = STDOUT; end; w.instance_variable_get(:@w) }
t(:super) { a = CArray.new([1, 2, 3]); [a[1], a[0, 2], a[-1]] }
t(:methods) { m = k(1).method(:hash); [m.name, m.original_name, m.owner, m.arity, CKey.instance_method(:each).name, k(1).method(:n) == k(1).method(:n)] }
t(:alias) { CKey.class_eval { alias_method :old_hash, :hash; alias_method :nn, :n; def n = -1 }; [k(8).old_hash, k(8).nn, k(8).n] }
module MFor end
t(:named) { MFor.const_set(:In, Module.new); module MFor::In; class Deep; class Er; end; end; end; [MFor::In::Deep, MFor::In::Deep::Er.name] }
t(:anon) { m = Module.new; Object.const_set(:MAnon, m); module MAnon; class In; def x = raise("x"); end; end; [MAnon::In, MAnon::In.new.class.name] }

t(:nap) { stop = false; th = Thread.new { nil until stop }; r = 6.times.map { |i| Thread.pass if i == 0; CCore.nap(i % 2, 60) }; stop = true; th.join; r }
# a loop of short calls: the timer fires as C is entered and left, and another Thread still gets its turns
t(:short_calls) { n = 0; c = k(1); th = Thread.new { 20.times { sleep 0.002; n += 1 } }; e = Process.clock_gettime(1) + 60; c.n until n == 20 || Process.clock_gettime(1) > e; th.kill; n }
t(:threads) { [CCore.threads, 20.times.map { CCore.threads }.uniq.size] }
t(:switch_in_c) { n = 0; ts = 3.times.map { Thread.new { 300.times { [k(2), k(3)].each { |x| x.each { |y| n += 1; Thread.pass if y == 1 } } } } }; ts.each(&:join); n }

# last: the core's own methods replaced
a = [1, 2, 3]
def plus(x, y) = x + y
def size(x) = x.size
100.times { plus(1, 2); size(a) }
t(:before) { [plus(1, 2), size(a), "a".upcase] }
CCore.override
t(:plus) { [plus(1, 2), 1 + 2, [1, 2].inject(:+)] }
t(:size) { [size(a), a.size, a.length] }
t(:upcase) { "a".upcase }
t(:label) { begin; "a".upcase; rescue => e; e.backtrace.first[/in .*/]; end }
puts "done"
