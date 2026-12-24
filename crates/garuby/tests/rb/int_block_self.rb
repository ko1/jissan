# A signal's handler (63: interrupt stress sends it) runs between two turns of a builtin's loop and gives the
# object that the block has for `self` a singleton class with a method: every later turn must see it.
# New code each time (a function made again too often gets no native calls), and `q`, of the old
# class, keeps the machine code for that alive.  What is printed holds with and without a signal.
LOOPS = {
  each: "a.each { |i| r << foo; q.foo; q.foo }",
  map: "a.map { |i| r << foo; q.foo; q.foo }",
  times: "a.size.times { |i| r << foo; q.foo; q.foo }",
  upto: "1.upto(a.size) { |i| r << foo; q.foo; q.foo }",
  step: "1.step(a.size, 1) { |i| r << foo; q.foo; q.foo }",
  hash: "$h.each { |k, v| r << foo; q.foo; q.foo }",
  sort: "a.sort_by { |k| r << foo; q.foo; q.foo; k }",
  with_index: "a.each_with_index { |k, v| r << foo; q.foo; q.foo }",
  select: "a.select { |k| r << foo; q.foo; q.foo }",
  inject: "a.inject(0) { |k, v| r << foo; q.foo; q.foo; k }",
}
a = (0...150).to_a
$h = a.to_h { |x| [x, x] }
trap(63) do
  if ($at -= 1) == 0
    o = $target
    $seen = $r.size
    def o.bar = "S".dup
  end
end
$at = 0
LOOPS.each do |name, code|
  ok = 0
  4.times do |k|
    n = 3 * k
    c = eval(<<~RUBY)
      Class.new do
        def bar = "C".dup
        def foo = [bar, bar].join.to_s
        def go(a, q, r)
          #{code}
        end
      end
    RUBY
    q = c.new
    3.times { c.new.go(a, q, []) }
    o = c.new
    $target, $at, $seen, $r = o, 1 + n, nil, []
    o.go(a, q, $r)
    $at = 0
    # (the turn that the signal came in may be past its call)
    ok += 1 if $seen.nil? || ($r[$seen + 1..] || []).all?("SS")
  end
  puts "#{name}: #{ok}"
end
