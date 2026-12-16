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
