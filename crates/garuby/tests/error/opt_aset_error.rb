# opt_aset's send: the builtin's frame and the caller's line are in the backtrace.
def set(a, i, v)
  a[i] = v
end
set([1, 2], 0, 3)
set([1, 2], "x", 3)
