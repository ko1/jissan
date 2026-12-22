# A literal that one op reads from its register and a later `opt_*_imm` op takes as its
# immediate: the register is given to another value in between (jitfuzz, seed 126 of gen.rb
# 82c6e75; docs/done.md).  With a threshold of 2 to 30 the site of `"" + t0` has seen a String
# and is the interpreter's op; its list of registers to store named the literal 5 too, whose
# register r1 holds the new string by then.
#   actual (before the fix, --jit):  29 10
#   expected:                        29 TypeError: no implicit conversion of Integer into String
def f1
  t0 = 5
  i = 0
  while i < 19
    i += 1
    t2 = t0 + 0
  end
  "" + t0
end
i = 0
while i < 31
  begin
    r = f1
    puts "#{i} #{r.inspect}" if i > 28
  rescue => e
    puts "#{i} #{e.class}: #{e.message}" if i > 28
  end
  i += 1
end
