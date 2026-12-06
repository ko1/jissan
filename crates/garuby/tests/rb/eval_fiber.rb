# Fiber.yield inside eval'd code, and a Binding used from another Fiber (docs/eval.md 4.5)

def gen
  t = 0
  Fiber.new do
    3.times { |i| eval("t += i; Fiber.yield t") }
    eval("Fiber.yield [:done, t]")
    :end
  end
end

f = gen
5.times { p f.resume }

def make
  k = 1
  binding
end
b = make
f2 = Fiber.new do
  b.eval("k += 10")
  Fiber.yield b.eval("k")
  b.eval("nk = k * 2")
  b.eval("[k, nk]")
end
p f2.resume
p f2.resume
p b.local_variables
p b.eval("nk")

f3 = Fiber.new do |x|
  y = eval("x + Fiber.yield(x * 2)")
  eval("y + 1")
end
p f3.resume(5)
p f3.resume(7)

# under GC: many evals keep their environments alive
def churn
  acc = []
  50.times { |i| acc << eval("s#{i % 3} = 'v' * #{i % 4 + 1}; [s#{i % 3}, #{i}]") }
  acc.last(3)
end
p churn
