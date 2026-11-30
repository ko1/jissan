# a size that is no Fixnum raises NotImplementedError in garuby (no Bignum) instead of panicking
def t; r = yield; p(r > 4611686018427387903 ? :big : r); rescue NotImplementedError; p :big; end
t { (1..4).size }
t { (-(2**62)..2**62 - 1).count }
t { (-(2**62)..2**62 - 1).size }
t { (1..1e30).size }
