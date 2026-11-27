# A FiberError nothing rescues.
f = Fiber.new { 1 }
f.resume
f.resume
