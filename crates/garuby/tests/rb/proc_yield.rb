# yield and block_given? in a Proc or lambda see the block of the method it was made in.
def make_proc = proc { |x| yield x * 2 }
def make_lambda = ->(x) { yield x + 1 }
def make_given = proc { block_given? }

pr = make_proc { |v| v + 100 }
p pr.call(1)
p make_lambda { |v| v * 10 }.call(1)
p make_given { }.call, make_given.call

# Called while the method still runs, and after.
def run_now
  inner = proc { yield :now }
  inner.call
end
p run_now { |s| s }

# Through several levels of blocks and Procs.
def outer_m
  [1, 2].map { |i| proc { yield i } }.map(&:call)
end
p outer_m { |i| i * 3 }

def pass_on(&b) = proc { yield }
p pass_on { :passed }.call

# A Proc made from a block passed with &, then yield in a block of a method it calls.
def each_twice
  yield 1
  yield 2
end
def collect_in_proc
  out = []
  pr = proc { |x| out << yield(x) }
  each_twice(&pr)
  out
end
p collect_in_proc { |x| x * 5 }

# g(...) in a block forwards the method's block.
def target(*a, **k, &b) = [a, k, b ? b.call : nil]
def fwd(...) = [1].map { target(...) }.first
p fwd(1, k: 2) { :blk }

# LocalJumpError when the method was given no block.
def no_block = proc { yield }
begin
  no_block.call
rescue LocalJumpError => e
  p e.message
end

