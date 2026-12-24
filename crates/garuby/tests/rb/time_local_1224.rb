# Time.local and Time.mktime.
#   Time.local(2026).year  actual (garuby 8554ab9): NoMethodError (undefined method 'local' for class Time)   expected: 2026
f = ->(t) { [t.year, t.mon, t.day, t.hour, t.min, t.sec, t.usec, t.utc?] }
p f[Time.local(2026, 12, 24, 1, 2, 3)], f[Time.local(2026)], f[Time.mktime(2026, "feb", 3)], f[Time.local(2026, 1, 1, 0, 0, 1, 500)]
p f[Time.local(3, 2, 1, 24, 12, 2026, nil, nil, nil, nil)]
[-> { Time.local }, -> { Time.local(2026, 13) }, -> { Time.local(2026, 1, 32) }].each do |x|
  x.call
rescue ArgumentError => e
  puts e.message
end
