# jitfuzz findings of class interp: garuby without the JIT differs from CRuby master (the oracle).
# Not about the JIT.  Found 2026-12-23 JST at master 8d24686 from the keys of run.rb's log,
# each cut down by hand to one expression.  `ruby found/interp_vs_cruby.rb` prints the expected
# lines, `garuby found/interp_vs_cruby.rb` the actual ones.
def t = (puts((yield).inspect) rescue puts "#{$!.class}: #{$!.message}")
t { s = +""; s[0] = "Z"; s }
#   actual:   IndexError: index 0 out of string
#   expected: "Z"
t { s = +"ab"; s[2] = "Z"; s }
#   actual:   IndexError: index 2 out of string
#   expected: "abZ"
t { "ab" * (2**64) }
#   actual:   ArgumentError: negative argument
#   expected: RangeError: bignum too big to convert into 'long'
t { "ab" * 2.5 }
#   actual:   ArgumentError: negative argument
#   expected: "abab"
t { [1, 2] * 2.5 }
#   actual:   TypeError: no implicit conversion of Float into Integer
#   expected: [1, 2, 1, 2]
t { 3 >> 1.5 }
#   actual:   TypeError: no implicit conversion of Float into Integer
#   expected: 1
t { 1 << 2.5 }
#   actual:   TypeError: no implicit conversion of Float into Integer
#   expected: 4
t { 2**64 << 1.5 }
#   actual:   TypeError: no implicit conversion of Float into Integer
#   expected: 36893488147419103232
t { 1[2.5] }
#   actual:   TypeError: no implicit conversion of Float into Integer
#   expected: 0
t { (2**64)[2.5] }
#   actual:   TypeError: no implicit conversion of Float into Integer
#   expected: 0
t { 7.to_s(2.5) }
#   actual:   ArgumentError: invalid radix 4503599627370497
#   expected: "111"
t { 15.round(-1.5) }
#   actual:   15.0
#   expected: 20
t { (-Float::INFINITY).divmod(3) }
#   actual:   FloatDomainError: NaN
#   expected: FloatDomainError: -Infinity
t { Float::INFINITY.div(2) }
#   actual:   FloatDomainError: NaN
#   expected: FloatDomainError: Infinity
t { 7.fdiv(nil) }
#   actual:   TypeError: nil can't be coerced into Float
#   expected: TypeError: nil can't be coerced into Integer
t { 1 + :sym }
#   actual:   TypeError: Symbol can't be coerced into Integer
#   expected: TypeError: :sym can't be coerced into Integer
t { "" > 9223372036854775807 }
#   actual:   ArgumentError: comparison of String with 9223372036854775807 failed: comparator returned nil
#   expected: ArgumentError: comparison of String with Integer failed: comparator returned nil
t { {1 => 2} < {1 => 2, 3 => 4} }
#   actual:   NoMethodError: undefined method '<' for an instance of Hash
#   expected: true
t { {1 => 2} > 3 }
#   actual:   NoMethodError: undefined method '>' for an instance of Hash
#   expected: TypeError: no implicit conversion of Integer into Hash
t { (1..3).clamp(1, 2) }
#   actual:   NoMethodError: undefined method 'clamp' for an instance of Range
#   expected: 1..2
t { "ab" * -1.0e20 }
#   actual:   ArgumentError: negative argument
#   expected: RangeError: float -1e+20 out of range of integer
t { o = Object.new; def o.method_missing(n, *r) = [n, r.size]; 10 - o }
#   actual:   TypeError: Object can't be coerced into Integer
#   expected: NoMethodError: undefined method '-' for an instance of Symbol
t { o = Object.new; def o.method_missing(n, *r) = [n, r.size]; 1.5 * o }
#   actual:   TypeError: Object can't be coerced into Float
#   expected: NoMethodError: undefined method '*' for an instance of Symbol
# A wrong number of arguments: CRuby's backtrace starts at the callee's `def` line, garuby's at
# the caller.
def two(a, b) = a
begin
  two(1)
rescue ArgumentError => e
  puts e.backtrace.map { |l| l.split(":")[1] }.join(",")
end
#   actual:   <the line of `two(1)`>
#   expected: <the line of `def two`>,<the line of `two(1)`>
# Last, because garuby ends here with an uncaught NotImplementedError:
t { raise TypeError, "m", ["bt:1"] }
#   actual:   raise with a backtrace (NotImplementedError)
#   expected: TypeError: m
