[900719925474099.25, 20.2655792236328125, 145220.537353515625,
 168454.663330078125, -20.2655792236328125, 1.2345678901234567,
 Float::MIN, Float::MAX, -0.0].each do |x|
  p [x.to_s, x.inspect, x.to_s.to_f == x]
end

n = 2**100
p [n.abs.equal?(n), n.magnitude.equal?(n), (-n).abs == n, (-n).abs.equal?(n)]
p [5[1.0], 5[2.9], 5[-1.9]]

begin
  1.divmod(Float::NAN)
rescue FloatDomainError => e
  p [e.class, e.message]
end

begin
  Complex(0, 1).to_i
rescue RangeError => e
  p [e.message, e.backtrace_locations.first.label]
end

begin
  Complex(0, 1).to_f
rescue RangeError => e
  p [e.message, e.backtrace_locations.first.label]
end

p Complex(1)
p Complex(1, nil, exception: false)
begin
  Complex(1, nil)
rescue TypeError => e
  p [e.class, e.message]
end
begin
  Complex(1, exception: nil)
rescue ArgumentError => e
  p [e.class, e.message]
end
