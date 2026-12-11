def t
  p yield
rescue => e
  p [e.class, e.message]
end
t { format("%#x|%#X|%#o|%#b|%#B|%#x|%#o", 255, 255, 8, 5, 5, 0, 0) }
t { format("%#.3o|%#08x|%#-8x|%#+x", 8, 255, 255, 255) }
t { format("%+x|% x|%#x|%08x|%-8x|", -255, 255, -255, -255, 255) }
t { format("%+b|% b|%#b|%08b|%.8b", -5, 5, -5, -5, -5) }
t { format("%#.0f|%#.0e|%#g|%g|%g|%g", 3.0, 3.0, 1.5, 100000.0, 1000000.0, 0.0001) }
t { format("%g|%G|%g|%.3g|%#.3g|%10.4g|%-10g|", 1e-5, 1e-5, 123456789.0, 3.14159, 1.0, 3.14159265, 2.5) }
t { format("%e|%E|%.0e|%+.2f|% .2f|%010.3f|%-10.1f|", 12345.678, 0.00012, 5.5, 2.0, 2.0, -3.14159, 2.25) }
t { format("%f|%e|%g|%5.1f|%-6f|%05f", Float::INFINITY, -Float::INFINITY, Float::NAN, Float::NAN, Float::INFINITY, Float::INFINITY) }
t { format("%a|%A|%a|%a|%a", 1.0, 0.5, -3.75, 0.0, 255.0) }
t { format("%*d|%-*d|%*d", 6, 42, 6, 42, -6, 42) }
t { format("%1$s %2$s %1$s", "a", "b") }
t { format("%<a>d %<b>s|%{a}-%{b}|%<a>5.1f|%-8<b>s|%5{a}|", a: 1, b: "x") }
t { format("%{zz}", { a: 1 }) }
t { format("%{a}", Hash.new { |_, k| "dflt-#{k}" }) }
t { format("%{a}", 1) }
t { format("%<a", a: 1) }
t { format("%d %{a}", 1) }
t { format("%1$d %d", 1) }
t { format("%d %1$d", 1) }
t { format("%<a>d %d", { a: 1 }) }
t { format("%0$d", 1) }
t { format("%2$d", 1) }
t { format("%5-d", 1) }
t { format("%.3-d", 1) }
t { format("%5*d", 1, 2) }
t { format("%*0$d", 7, 5) }
t { format("%1$*2$.*3$d", 5, 8, 3) }
t { format("%%|%5%|") }
t { format("%c|%c|%5c|%-5c|%c", 65, "z", 66, "y", "") }
t { format("%c", -1) }
t { format("%\0d", 1) }
t { format("%d %d %d", "0x1f", 3.99, Rational(7, 2)) }
t { o = Object.new; def o.to_int; 9; end; format("%d", o) }
t { format("%d", :a) }
t { format("%d", nil) }
t { format("%d", "zz") }
t { Integer(Object.new) }
