# BEGIN { } runs first, in the scope of the top level
puts "main 1"
x = 10
BEGIN { puts "begin 1"; y = 5; $z = y + 1 }
puts "main 2 #{$z}"
BEGIN { puts "begin 2" }
p y
p defined?(x)
p [1, 2].map { |i| i + $z }
