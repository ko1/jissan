def t; r = yield; p r; rescue Exception => e; puts "#{e.class}: #{e.message}"; end
t { 0 << 2**70 }; t { 0 >> 2**70 }; t { 1 << 2**70 }; t { -1 >> 2**70 }; t { 5 >> -2 }; t { 5 << -2 }; t { -5 << -70 }; t { 2**70 >> 2**70 }; t { -(2**70) >> 2**70 }
t { 1 << nil }; t { 1 << "a" }; t { 1 << 1.9 }; t { 1[1.9] }; t { 2**70 [70] }; t { (2**70)[70] }; t { (-1)[2**70] }; t { 5[-(2**70)] }
t { 255.round(-3) }; t { 499.round(-3) }; t { 500.round(-3) }; t { 500.round(-3, half: :down) }; t { 1500.round(-3, half: :even) }; t { 2500.round(-3, half: "even") }; t { -500.round(-3) }; t { 5.round(-1, half: :foo) }; t { 5.round(-1, half: 3) }; t { 5.round(1, 2) }; t { (10**30).round(-30) }; t { (5*10**29).round(-30) }; t { 5.round(-2**31) }; t { 5.round(2**40) }
t { 0.bit_length }; t { -1.bit_length }; t { (2**64).bit_length }; t { (-(2**64)).bit_length }; t { (2**61).bit_length }; t { (-(2**62)).bit_length }
t { 12.gcd(-18) }; t { 0.gcd(0) }; t { 12.lcm(0) }; t { (2**70).lcm(-6) }; t { 12.gcd(1.0) }; t { 12.gcd }
t { 5.0.divmod(0) }; t { -7.5.divmod(2) }; t { Float::INFINITY.divmod(2) }; t { 7.0.divmod(Float::INFINITY) }; t { -7.0.divmod(Float::INFINITY) }; t { Float::NAN.divmod(1) }; t { 1.0.divmod(nil) }; t { 0.0.divmod(-3) }; t { -0.0 % 5 }; t { 1e300.divmod(1e-10)[0] > 0 }
t { 5.0.div(0.0) }; t { 5.0.div(2) }; t { 5.0.div(nil) }; t { 5.0.div("a") }
t { 255.to_s(2.9) }; t { 255.to_s(1) }; t { 255.to_s(nil) }; t { (2**70).to_s(36) }
t { "ab" * 2.9 }; t { "ab" * -1 }; t { "ab" * nil }; t { "ab" * 2**70 }; t { [1, 2] * "," }; t { [1, 2] * nil }; t { [1, 2] * 2.9 }; o = Object.new; def o.to_str = "-"; t { [1, 2] * o }; q = Object.new; def q.to_str = 3; t { [1, 2] * q }
s = +"abc"; t { s[3] = "Z"; s }; t { s[5] = "Z" }; t { s[-5] = "Z" }
t { raise ArgumentError, "x", ["a:1", "b:2"] }; begin; raise ArgumentError, "x", ["a:1", "b:2"]; rescue => e; p e.backtrace, e.backtrace_locations; end
begin; raise ArgumentError, "x", nil; rescue => e; p e.backtrace.size; end
t { raise ArgumentError, "x", 3 }; t { raise 3, "x", [] }; t { raise "a", "b", "c", "d" }
begin; raise ArgumentError.new("y"), "z", ["q"]; rescue => e; p e.message, e.backtrace; end
begin; begin; raise "in"; rescue; raise TypeError, "out", ["k"]; end; rescue => e; p e.cause.message, e.backtrace; end
class CoB < BasicObject; def method_missing(n, *a) = n == :coerce ? [a[0], 5] : super; end
t { 3 + CoB.new }; t { 3 < CoB.new }; t { 3.5 * CoB.new }; t { 3 <=> CoB.new }
class C2; def respond_to?(m, p = false) = false; def coerce(o) = [o, 1]; end
t { 3 + C2.new rescue p $!.message.sub(/0x\h+/, "") }
t { 1 < :a }; t { 1 + :a }; t { 1.0 + :a }; t { 1 + nil }; t { 1.fdiv(nil) }; t { 1 < nil }; t { [3, "a"].sort }; t { [3, nil].max }; t { 2 ** nil }
class Integer; alias g gcd; def gcd(o) = 7; end; t { 12.gcd(18) }; t { 12.lcm(18) }
