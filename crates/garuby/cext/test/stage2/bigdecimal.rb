def t(label)
  puts "#{label}: #{yield.inspect}"
rescue Exception => e
  puts "#{label}: raised #{e.class}: #{e.message.lines.first&.chomp}"
end
require "bigdecimal"; require "bigdecimal/util"
B = ["0", "1.5", "-3.25", "1e50", "0.1", "123456789.987654321", "NaN", "Infinity"].map { |s| BigDecimal(s) }
t(:to_s) { B.map { |b| [b.to_s, b.to_s("F"), b.inspect, b.to_f] } }
t(:arith) { a, b = B[5], B[2]; [a + b, a - b, a * b, a.div(b, 20), a % b, a ** 3, -a, a.abs].map(&:to_s) }
t(:round) { a = BigDecimal("1234.5678"); [a.round, a.round(2).to_s, a.floor, a.ceil(1).to_s, a.truncate(3).to_s, a.round(1, :half_even).to_s] }
t(:cmp) { [B[1] > 1, B[1] == 1.5, B[1] <=> B[2], B[0].zero?, B[6].nan?, B[7].infinite?, B[1] > nil] }
t(:conv) { ["1.25".to_d.to_s, 3.to_d.to_s, 0.1.to_d.to_s, (1/3r).to_d(10).to_s, B[1].to_r, B[2].to_i, B[1].hash == BigDecimal("1.50").hash] }
t(:sqrt) { BigDecimal("2").sqrt(30).round(30).to_s }
t(:bad) { BigDecimal("abc") }
t(:bad2) { BigDecimal(nil) }
t(:exc) { [BigDecimal("x", exception: false), BigDecimal(" 1_000.5 ").to_s] }
t(:zerodiv) { B[1] / 0 }
t(:mode) { BigDecimal.mode(BigDecimal::ROUND_MODE) }
t(:split) { B.first(6).map { |b| [b.split, b.precision, b.scale, b.exponent, b.sign] } }
t(:mixed) { [1 + B[1], 2.5 * B[1], B[1] + 1r, B[1] + 2**70].map(&:to_s) }
t(:many) { x = BigDecimal("0"); 1000.times { |i| x += BigDecimal(i) / 7 }; x.round(20).to_s }
t(:key) { a, b = BigDecimal("1.5"), BigDecimal("1.50"); [{ a => 1 }[b], [a, b].uniq.size, ([a] - [b]).size, [[a], [b]].uniq.size] }
puts "done"
