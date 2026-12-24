# Integer#divmod by an infinity, Struct#select with its own each, Proc#clone(freeze:), Float indexes and widths (NUM2LONG: RangeError)
def t(n); r = begin; yield; rescue Exception => e; "#{e.class}: #{e.message}"; end; puts "#{n}: #{r.inspect}"; end
t(:a1) { 7.divmod(-Float::INFINITY) }
t(:a2) { 2.5.remainder(Float::INFINITY) }
t(:a3) { 7.remainder(Float::INFINITY) }
t(:a4) { 7.divmod(Float::INFINITY) }
t(:a5) { 7.0.divmod(-Float::INFINITY) }
t(:a6) { -7.divmod(Float::INFINITY) }
t(:a7) { 7.modulo(-Float::INFINITY) }
t(:a8) { (2**64).divmod(-Float::INFINITY) }
t(:a9) { (2**64).remainder(Float::INFINITY) }
class Q < Struct.new(:a); def each; puts "each!"; super; end; end
t(:b1) { Q.new(1).select { true } }
t(:b2) { Q.new(1).to_a }
t(:e1) { proc {}.clone(freeze: true).frozen? }
t(:e2) { proc {}.clone(freeze: false).frozen? }
t(:e3) { lambda {}.clone(freeze: true).frozen? }
t(:e4) { proc {}.clone(freeze: nil).frozen? }
t(:f1) { (2**64)[Float::NAN] }
t(:f2) { "a".ljust(Float::NAN) }
t(:f3) { "a".rjust(Float::INFINITY) }
t(:f4) { "a".center(Float::NAN) }
t(:f5) { (2**64)[Float::INFINITY] }
t(:f6) { 5[Float::NAN] }
t(:f7) { [1][Float::NAN] }
t(:f8) { "a" * Float::NAN }
t(:f9) { [1] * Float::INFINITY }
t(:big1) { 5[1.5] }
t(:big2) { 5[Float::INFINITY] }
t(:big3) { 5[-Float::INFINITY] }
t(:big4) { (2**64)[1.5] }
t(:big5) { (2**64)[1e30] }
t(:big6) { (2**64)[-1e30] }
t(:big7) { (2**64)[Float::NAN] }
t(:big8) { (-2**64)[-Float::INFINITY] }
t(:big9) { 5[Float::NAN] }
t(:big10) { 5[1e30] }
t(:w1) { "abc".ljust(-(2.0**63)) }
t(:w2) { "abc".center(-(2**63)) }
t(:w3) { Array.new(Float::NAN) }
t(:w4) { [[1, [2]]].flatten(Float::INFINITY) }
