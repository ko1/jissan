def t
  r = yield
  p r
rescue Exception => e
  puts "#{e.class}: #{e.message}"
end
t { [2**63].pack("Q").bytes }
t { [-2**63].pack("q").unpack1("q") }
t { [2**70].pack("w").unpack1("w") }
t { Time.at(0.1).subsec }
t { Time.at(2**40).year }
t { 1.0.next_float.to_r }
t { 2**64 / 3r }
t { (2**64).to_r ** 2 }
t { Rational("1e40") }
t { "1e40".to_r }
t { 1e40.to_r }
t { 1e40.rationalize(1) }
t { 3.14.rationalize }
t { Complex(2**64, 1) * 2 }
t { (2**64).to_c.abs }
t { [2**64 - 1].pack("Q").unpack1("Q") }
t { [-1].pack("q").unpack1("Q") }
t { Time.at(0.1).subsec }
t { Time.at(1.1).subsec }
t { Time.at(0.1).utc.inspect }
t { Time.at(1.5).nsec }
t { Time.at(1.1).nsec }
t { Time.at(1.1).usec }
t { Time.at(1.1).to_f }
t { Time.at(1.1).to_r }
t { (Time.at(1.1) + 0.2).subsec }
t { Time.at(1.1).round(3).subsec }
t { Time.at(-0.3).utc.inspect }
# Counts and ends past a Fixnum stop instead of running on
t { [1, 2].values_at(0, 0..2**63 - 1).size > 0 }
t { {}.cycle(2**62) { } }
t { [].cycle(2**62) { } }
t { [1].cycle(2**64) { } }
t { (1..10).step(2).last(2**62) }
t { (1..2**62).step(2).last(2) }
t { [(0...2**64).max(2), (2**64 - 2..2**64).max(5), (0...2**64).max, (2**64..1).max, (2**64..1).max(2), (2**64..2**64 + 3).min(2)] }
t { [(1..2**64).min { |a, b| break 7 }, (1..2**64).max { |a, b| break 8 }, (1..-2**64).min { |a, b| a <=> b }] }
t { Complex(2, 0) ** (2**70) }
t { Complex(0, 0) ** (2**70) }
t { Complex(0, 1) ** (2**70) }
t { Complex(-1, 0) ** (2**70 + 1) }
t { 7.digits(2r) }
t { 7.digits(1.5) }
t { 7.digits(nil) }
t { "1e999999999999".to_r }
t { "1/1e2".to_r }
t { "1.5/3e1".to_r }
t { "2e30".to_r }
# Long conversions and products
x = 3**20000 * 7 + 12345
y = 7**5000 - 1
t { [x.to_s.size, x.to_s[-30..], x.to_s(2).size, x.to_s(7)[0, 30], (-x).to_s(36)[0, 30]] }
t { (10**3000).to_s == "1" + "0" * 3000 }
t { [x * y % 1000003, (x * y) / y == x, (x * y + 5) % y, x * x % 999983] }
t { Integer(x.to_s) == x }
class BigHash; def hash = 2**70; end
t { [{ BigHash.new => 1 }.size, [BigHash.new, BigHash.new].uniq.size] }
