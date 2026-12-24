# $stdout = $stderr, an object with a `write`, and IOs with a `write` of their own.
class W; def initialize = @a = []; def write(*a) = (@a << a; a.sum { |x| x.to_s.size }); def a = @a; end
class W1; def initialize = @a = []; def write(x) = (@a << x; 1); def a = @a; end
class WO < BasicObject; def initialize = @a = []; def write(*x) = (@a << x; 1); def a = @a; def respond_to?(*) = true; end
def run
  p 1; p; p 1, 2; puts "a"; puts; puts [1, [2, nil]]; puts "x\n", :y; print 1, 2; print "z\n"; putc "q" rescue 0; printf("%d\n", 3); display; $stdout << 4 << "\n" rescue STDOUT.puts($!.class); puts nil; p nil; putc 10; "s".display; $_ = "dollar"; print
  $, = nil
end
$stdout = $stderr
run
$stdout = STDOUT
STDOUT.puts "--"
[W, W1].each do |c|
  w = c.new
  $stdout = w
  begin; run; rescue => e; STDOUT.puts e.class, e.message.gsub(/0x\h+/, "XX"); end
  $stdout = STDOUT
  p w.a
end
w = WO.new
$stdout = w
begin; puts "wo"; rescue NoMethodError; STDOUT.puts :nome; end
$stdout = STDOUT
[1, nil, Object.new, "str"].each { |x| begin; $stdout = x; STDOUT.puts "ok"; rescue TypeError => e; STDOUT.puts e.message.gsub(/0x\h+/, "XX"); ensure $stdout = STDOUT; end }
$l = []
def $stderr.write(*a) = ($l << a; 1)
$stdout = $stderr
p 1; puts 2, 3; print 4
$stdout = STDOUT
p $l
$l = []
def STDOUT.write(*a) = ($l << a; 1)
p 1; puts 2, 3; print 4; puts; $stdout.puts 5; $stdout.print 6; $stdout << 7; putc "8"; printf("9")
class << STDOUT; remove_method :write; end
p $l
$l = []
def STDOUT.puts(*a) = ($l << a)
puts 1, 2
class << STDOUT; remove_method :puts; end
p $l
