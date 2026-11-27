# Setting a constant again warns (stderr), with where it was set before; then an uncaught error.
X = 1
X = 2
module A; Y = 1; end
A::Y = 3
module A; Y = 4; end
$VERBOSE = nil
X = 5
$VERBOSE = false
class B; end
B = 1
Z ||= 1
Z ||= 2
W = 1
W += 1
C2 = Class.new
C2 = 3
String = 1
Comparable = 2
M2 = Module.new
M2::K = 1
M2::K = 2
raise "end"
