def t; p yield; rescue Exception => e; p [e.class, e.message]; end
t { "aBc".swapcase }
t { "ß".swapcase }
t { "ÀBç".swapcase }
t { "hello WÖRLD".swapcase(:ascii) }
t { "aBc".swapcase(:fold) }
t { "aBc".swapcase(:turkic) }
t { "aBc".swapcase(:bogus) }
t { "a".swapcase(:ascii, :ascii) }
%w[upcase downcase capitalize swapcase].each do |m|
  t { s = +"aBcÉ é"; [s.send(m + "!"), s] }
  t { s = +"abc"; [s.send(m + "!"), s] }
  t { s = +"ABC"; [s.send(m + "!"), s] }
  t { s = +"1 2"; [s.send(m + "!"), s] }
  t { s = +""; [s.send(m + "!"), s] }
  t { s = +"ÀbÉ"; [s.send(m + "!", :ascii), s] }
  t { s = +"aB"; [s.send(m + "!", :bogus), s] }
end
s = +"xYz"
t { s.swapcase!.equal?(s) }
t { s }
