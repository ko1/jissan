def t(label)
  puts "#{label}: #{yield.inspect}"
rescue Exception => e
  puts "#{label}: raised #{e.class}: #{e.message.lines.first&.chomp}"
end
require "date"
D = Date.new(2026, 12, 24)
t(:basic) { [D, D + 10, D >> 2, D << 13, D.next, D.prev_month, D.yday, D.cwday, D.cweek, D.wday, D.jd, D.leap?, D.to_s] }
t(:diff) { [D - Date.new(2026, 1, 1), D <=> Date.new(2027, 1, 1), D === DateTime.new(2026, 12, 24, 5), (Date.new(2026,1,30)..Date.new(2026,2,2)).map(&:to_s)] }
t(:strftime) { D.strftime("%Y-%m-%d %a %b %j %U %% %e %-d %^A %10Y %s") }
t(:parse) { ["2026-12-24", "24 Dec 2026", "Dec 24, 2026", "20261224", "H31.04.30", "2026-W52-4", "Thu Dec 24 2026"].map { |s| Date.parse(s).to_s } }
t(:parse_bad) { Date.parse("nope") }
t(:_parse) { Date._parse("2026-12-24 10:20:30.5 +09:00") }
t(:iso) { [Date.iso8601("2026-12-24"), Date.rfc3339("2026-12-24T01:02:03+00:00"), Date.httpdate("Thu, 24 Dec 2026 00:00:00 GMT")].map(&:to_s) }
t(:strptime) { [Date.strptime("24/12/26", "%d/%m/%y").to_s, DateTime.strptime("2026-12-24 01:02:03 +0900", "%Y-%m-%d %H:%M:%S %z").to_s] }
t(:dt) { d = DateTime.new(2026, 12, 24, 1, 2, 3.5, "+09:00"); [d, d.hour, d.sec_fraction, d.offset, d.new_offset(0).to_s, d.iso8601(3), d.to_time.to_i] }
t(:invalid) { Date.new(2026, 2, 30) }
t(:valid) { [Date.valid_date?(2026, 2, 28), Date.valid_date?(2026, 2, 29), Date.gregorian_leap?(2000)] }
t(:time) { [Time.at(0).utc.to_date.to_s, D.to_time.class, Time.utc(2026, 1, 2).to_datetime.to_s] }
t(:frozen) { [D.frozen?, D.hash == Date.new(2026, 12, 24).hash, { D => 1 }[Date.new(2026, 12, 24)]] }
t(:old) { [Date.new(1582, 10, 4).next.to_s, Date.new(-1, 1, 1).to_s, Date.jd(0).to_s] }
t(:many) { d = D; 2000.times { d += 1 }; [d.to_s, 500.times.map { |i| Date.parse("2026-01-#{i % 28 + 1}").yday }.sum] }
puts "done"
