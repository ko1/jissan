# An exception nothing rescues in a fiber: resume raises it; the backtrace is the fiber's.
def work(n)
  raise ArgumentError, "in the fiber" if n == 0
  work(n - 1)
end

def start
  f = Fiber.new do
    Fiber.yield 1
    [2].each { |x| work(x) }
  end
  f.resume
  f.resume
end

start
