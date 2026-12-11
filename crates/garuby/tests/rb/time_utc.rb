t = Time.utc(2000, 1, 2, 3, 4, 5)
p t
p Time.gm(2024, "feb", 29, 23, 59, 59)
p Time.utc(1969, 12, 31, 23, 59, 59).to_i
p Time.utc(1900).to_i
p Time.utc(2000, 3, 1).to_i
p Time.utc(2000, 12, 31, 0, 0, 0, 500).usec
p Time.utc(2000, 1, 1, 0, 0, 1.5).nsec
p Time.utc("2001", "12", "3").day
p [t.yday, Time.utc(2024, 12, 31).yday, Time.utc(2023, 12, 31).yday]
p [t.gmt?, t.gmt_offset, t.gmtoff, t.sunday?, t.sunday? || t.monday?]
p t.asctime
p t.ctime
p t.to_a
p t.strftime("%a %A %b %B %j %u %w %I %p %h")
p Time.utc(2000, 1, 1, 13).strftime("%I %p")
u = Time.utc(2000, 1, 1, 0, 0, 0, 123456.789r)
p [u.floor(3).nsec, u.ceil(3).nsec, u.round(3).nsec, u.round.nsec, u.floor.nsec]
p u.subsec
p t.subsec
begin
  Time.utc(2000, 13)
rescue ArgumentError => e
  p e.message
end
