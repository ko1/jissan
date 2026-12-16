def t; yield; rescue Exception => e; puts "#{e.class}: #{e.message[0,80]}"; end
t { p Integer("x", exception: false) }
t { p Integer("10", 2, exception: false) }
t { p Integer("12", 2, exception: false) }
t { p Integer(nil, exception: false) }
t { p Integer("0x1f", 16) }
t { p Integer("0b11", 16) }
t { p Integer("-ff", 16) }
t { p Integer(" 1_0 ", 8) }
t { p Integer("10", 37) }
t { p Integer("10", 1) }
t { p Integer("10", -2) }
t { p Integer("10", 0) }
t { p Integer("0x10", 0) }
t { p Integer("10", nil) }
t { p Integer(10, 2) }
t { p Integer(10.5) }
t { p Integer(10.5, exception: false) }
t { p Integer("10", "2") }
t { p Integer("zz", 36) }
t { p Integer("") }
t { p Integer(Object.new, exception: false) }
t { p Integer(1,2,3) }
t { p Integer("0o17", 8) }
t { p Integer("017", 8) }
t { p Integer("08", 8) }
t { p Integer("0_8", 10) }
t { p Integer("0d19", 10) }
t { p Integer("0d19") }
t { p Integer("1e3") }
t { p Integer(Float::NAN) }
t { p Integer(nil) }
