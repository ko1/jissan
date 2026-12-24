# The backtrace of what a handler raises: the handler, then the place it interrupted.
trap(:USR1) { raise ArgumentError, "in the handler" }
def g = 3.times { |i| Process.kill(:USR1, $$) if i == 1 }
g
