def t; yield; rescue Exception => e; puts "#{e.class}: #{e.message[0,80]}"; end
t { p Integer.sqrt(24), Integer.sqrt(10**40), Integer.sqrt(4.9), Integer.sqrt(2**64), Integer.sqrt(0), Integer.sqrt(1), Integer.sqrt(3) }
t { p Integer.sqrt(-1) }
t { p "aaabbb  cc".squeeze, "aaabbb".squeeze("a"), "aabbcc".squeeze("a-b") }
t { p "hello".tr_s("el", "*"), "aabbcc".tr_s("ab","x") }
t { p "aaa".squeeze! , "abc".squeeze! }
t { p(/(?<a>x)(?<b>y)?/.match("x").named_captures) }
t { p(/(?<a>x)(?<b>y)?/.match("xy").named_captures(symbolize_names: true)) }
t { p Integer.try_convert("1"), Integer.try_convert(1.5), Integer.try_convert(3) }
t { p 12.gcdlcm(18) }
t { p "yellow moon".squeeze, "  a   b ".squeeze(" "), "aabbccdd".squeeze("a-c", "^b"), "aaa".squeeze! }
t { p "hello".tr_s("l", "r"), "hello".tr_s("el", "yx"), "hello".tr_s("^l", "*"), "hello".tr_s("l", ""), "aa".tr_s!("b","c"), "aab".tr_s!("a","c") }
t { p 12.gcdlcm(-18) }
t { o = Object.new; def o.to_int = 7; p Integer.try_convert(o), Integer.try_convert(nil) }
t { o = Object.new; def o.to_int = "x"; p Integer.try_convert(o) }
t { p(/(?<a>x)|(?<a>y)/.match("y").named_captures, /(x)/.match("x").named_captures) }
