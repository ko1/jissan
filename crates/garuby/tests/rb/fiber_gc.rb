# Suspended fibers that nothing refers to are collected; the others keep their stacks and state.

def churn(n = 200)
  a = nil
  n.times { |i| a = [i, "s#{i}", [i]] }
  GC.start
  a
end

# Abandoned Enumerator#next: each leaves a suspended fiber.
3000.times { e = [1, 2, 3].each; e.next }
churn
puts "abandoned ok"

# Some kept, some abandoned: the kept ones go on where they stopped.
kept = []
100.times do |i|
  e = [i, i + 1, i + 2].each
  e.next
  kept << e if i % 10 == 0
  churn(5)
end
churn
p kept.map { |e| [e.next, e.peek] }

# A suspended fiber that only another suspended fiber's local refers to.
outer = Fiber.new do
  inner = Fiber.new { x = "inner"; Fiber.yield x * 2; "#{x} end" }
  Fiber.yield inner.resume
  churn
  Fiber.yield inner.resume
  inner.alive?
end
p outer.resume
churn
p outer.resume
p outer.resume

# The fiber that resumed this one is a root even if its object is not referred to.
r = Fiber.new do
  Fiber.new { churn; Fiber.yield :in; churn; :inner_done }.then { |f| [f.resume, churn && f.resume] }
end.resume
p r

# Fiber.current of a fiber whose object nothing else refers to.
p Fiber.new { churn; f = Fiber.current; churn; [f.alive?, f.equal?(Fiber.current)] }.resume

# An ended fiber's object stays usable.
done = Fiber.new { :x }
done.resume
churn
p done.alive?
begin
  done.resume
rescue FiberError => e
  p e.message
end

# A chain of suspended fibers kept only through each other.
head = nil
20.times do |i|
  prev = head
  head = Fiber.new { Fiber.yield i; prev ? prev.resume : :end }
  head.resume
end
churn
n = 0
x = head.resume
x = head.resume while x.is_a?(Integer) && (n += 1) < 100
p x

# Fiber.new in a loop that drops them, created and not run.
1000.times { Fiber.new { :never } }
churn
puts "created ok"

# A fiber left by transfer and dropped.
main = Fiber.current
t = Fiber.new { main.transfer :from_t; :unreachable }
p t.transfer
t = nil
churn
puts "transfer ok"
