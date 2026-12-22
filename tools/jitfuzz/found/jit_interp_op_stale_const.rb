# jitfuzz finding (class jit): wrong result, no exception.  Found 2026-12-23 JST at master 8d24686,
# seed 126 of gen.rb 82c6e75 (mode `jit`), reduced.
#
#   garuby --jit found/jit_interp_op_stale_const.rb     (also GARUBY_JIT_THRESHOLD=2..30)
#   actual:   29 10
#             30 10
#   expected: 29 TypeError: no implicit conversion of Integer into String
#             30 TypeError: no implicit conversion of Integer into String
#   (expected is what CRuby master, garuby without --jit, and GARUBY_JIT_THRESHOLD=1 print)
#
# Where: f1 is `v1 = lit 5; ...loop...; v1 = new_string ""; v1 = opt_plus_imm v1, 5`.  The site
# has seen a String, so the body is compiled with the generic op (`interp #11 [v12, v2]`): the
# inputs are the new string (v12) and the constant 5 that r1 held before (v2, kept alive by the
# loop).  TOSSAN (--jit-dump=tossan) then stores both into slot 1, the stale one last:
#     v2@1 = load_slot 1 / store_slot 1, v2 / store_slot 1, 11 / call_rt ...(vm, 11, ...)
# and the helper computes 5 + 5.  With threshold 1 the site has no profile, a guarded
# fixnum_add is emitted and its side exit is right (its snapshot lists r1 twice as well, the
# fresh value last).  Suspect: jit/build.rs, the inputs of an `interp` op keep the old binding
# of a register the previous `interp` op (new_string) wrote.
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
