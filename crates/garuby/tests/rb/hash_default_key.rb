def t; yield; rescue Exception => e; puts "#{e.class}: #{e.message}"; end
h = Hash.new(5)
t { p h.default }
t { p h.default(:a) }
t { p h.default(1, 2) }
h2 = Hash.new { |hh, k| k.to_s * 2 }
t { p h2.default }
t { p h2.default(:zz) }
t { p h2.size }
