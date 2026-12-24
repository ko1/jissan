# bench.rb DIR WHAT N: N calls of WHAT (`none`: the empty loop), for `perf stat -e instructions:u`.
$LOAD_PATH.unshift(ARGV[0]); require "cext_bench"
class CextBench; def foo = nil; end
o = CextBench.new; s = "a string"; a = (1..100).to_a; n = ARGV[2].to_i; i = 0
case ARGV[1]
when "none" then while i < n; i += 1; end
when "builtin" then while i < n; s.frozen?; i += 1; end
when "nop0" then while i < n; o.nop0; i += 1; end
when "nop1" then while i < n; o.nop1(s); i += 1; end
when "nopv" then while i < n; o.nopv(s, i); i += 1; end
when "len" then while i < n; o.len(s); i += 1; end
when "ptr" then while i < n; o.ptr(s); i += 1; end
when "ptr_new" then while i < n; o.ptr("a string"); i += 1; end
when "new_str" then while i < n; o.new_str; i += 1; end
when "call" then while i < n; o.call(o); i += 1; end
when "yield1" then while i < n; o.yield1(i) { |x| x }; i += 1; end
when "sum100" then while i < n; o.sum(a); i += 1; end
when "incr" then while i < n; o.incr; i += 1; end
when "new" then while i < n; CextBench.new; i += 1; end
end
