# loaded by jit_refine.rb: a file with a `using` of its own
module InnerR
  refine(V) { def dbl = super + 50 }
  refine(Integer) { def %(o) = 3 }
end
using InnerR
$inner = [
  ->(n) { s = 0; i = 0; v = V.new(3); while i < n; s += v.dbl; i += 1; end; s },
  ->(n) { s = 0; n.times { |i| s += i % 5 }; s },
  ->(n) { v = V.new(1); s = 0; n.times { s += v.call_dbl }; s },
]
