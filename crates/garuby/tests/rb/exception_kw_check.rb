def t(s)
  r = begin; eval(s).inspect; rescue Exception => e; "#{e.class}: #{e.message}"; end
  puts "#{s} => #{r}"
end
t "Complex(1, exception: 1)"
t "Rational(1, exception: 1)"
t "Float('1', exception: 1)"
t "Complex(1, 2, exception: false)"
t "Complex('x', exception: false)"
