# Fiber#raise: the backtrace is where the fiber is suspended.
def wait = Fiber.yield
f = Fiber.new { wait }
f.resume
f.raise "from outside"
