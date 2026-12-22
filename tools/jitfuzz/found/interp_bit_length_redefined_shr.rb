# jitfuzz finding of class timeout in mode interp (no JIT needed).  Found 2026-12-23 JST at master
# 8d24686, seed 84 of gen.rb 82c6e75, reduced.
#
#   garuby found/interp_bit_length_redefined_shr.rb
#   actual:   does not end (Integer#bit_length, ext.rb: `n >>= 32` / `n >>= 1` in a loop,
#             calls the redefined Integer#>>)
#   expected: 65
#
# The general form: a builtin written in Ruby calls operators the program can redefine.  CRuby
# has it too in places (`Integer#times` calls the redefined `Integer#<`, garuby's does not), so
# counts of calls of a redefined operator differ both ways; jitfuzz does not compare such
# programs with CRuby (`# jitfuzz: no-oracle`).
class Integer
  alias_method :__o_sub, :-
  def >>(o) = __o_sub(o)
end
p 18446744073709551616.bit_length
