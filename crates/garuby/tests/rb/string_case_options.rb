def t; yield; rescue Exception => e; puts "#{e.class}: #{e.message}"; end
[[], [:ascii], [:turkic], [:lithuanian], [:fold], [:bogus], [1], [:turkic, :lithuanian], [:lithuanian, :turkic],
 [:turkic, :ascii], [:turkic, :turkic], [:lithuanian, 1], [:ascii, :fold], [:fold, :turkic], [:ascii, :ascii, :ascii]].each do |o|
  %w[upcase downcase capitalize].each do |m|
    t { p [m, o, "aBÄé".send(m, *o)] }
  end
end
t { p "éaBÄ".capitalize(:ascii), "ABCdef".downcase(:ascii) }
