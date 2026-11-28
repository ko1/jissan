# The constant-reassign warning goes through Warning.warn (both lines in one message).
def Warning.warn(msg, **kw)
  print "W<#{msg.split(__FILE__).join("F").inspect} #{kw.inspect}>\n"
end
X = 1
X = 2
module A; Y = 1; end
A::Y = 3
A.const_set(:Y, 4)
String = 1
$VERBOSE = nil
X = 5
$VERBOSE = false
X = 6
def Warning.warn(msg, **kw)
  raise "from warn"
end
begin
  X = 7
rescue => e
  p e
end
p X
$VERBOSE = true
begin
  $nope
rescue => e
  p e
end
