$VERBOSE = nil
d = Object.new
def d.write(*a) = (STDOUT.print("[wv #{a.inspect}]"); 1)
o = $stdout; $stdout = d; puts "hey"; puts "x"; print "a"; p 1;  $stdout = o
puts
d = Object.new
def d.write(a) = (STDOUT.print("[w #{a.inspect}]"); 1)
o = $stdout; $stdout = d; puts "hey", "x\n", [1, nil]; print "a", "b"; p 1;  $stdout = o
puts
c = String.new
def c.write(s) = (self << s; 1)
$stdout = c; puts "hey"; print "a", "b"; $stdout = o
p c
