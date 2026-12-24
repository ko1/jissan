# Fiber.yield from inside Rust builtins that called Ruby back (a block, <=>, hash, eql?, to_s,
# inspect, initialize, method_missing, coerce-like callbacks), while the resumer allocates:
# the builtin goes on with its receiver and arguments after the objects have moved (run with
# GARUBY_GC_STRESS=1 by cargo test).

def churn
  a = []
  20.times { |i| a << "s#{i}" << [i, i.to_s] << { i => i.to_s } }
  a.size
end

# Runs the fiber to its end; between resumes, allocates.  Returns what it yielded and its value.
def drive(f)
  out = []
  while true
    v = f.resume
    churn
    break out << [:end, v] unless f.alive?
    out << v
  end
  out
end

# The order and the number of the comparisons Array#sort makes is CRuby's own and changed (2026-12-24, 97ba7325bc):
# only that every yield was a comparison, that there was one, and the result are printed.
def drive_sort(f)
  r = drive(f)
  [r.last, r.size > 1, r[0...-1].all? { |s| s.match?(/\A(cmp|<=>) \d \d\z/) }]
end

# --- Integer#step, #times, #upto, #downto
p drive(Fiber.new { r = []; 1.step(10, 3) { |i| r << Fiber.yield("step#{i}") }; r.size })
p drive(Fiber.new { 3.times { |i| Fiber.yield("times#{i}") } })
p drive(Fiber.new { 5.upto(7) { |i| Fiber.yield([i, i.to_s]) }; 7.downto(6) { |i| Fiber.yield(i.to_s * 2) } })

# --- Array#each, #map, #each_index, #sort with a block, #sort (<=>), #uniq, #index, #include?
p drive(Fiber.new { ["a", "b", "c"].each { |s| Fiber.yield(s + "!") } })
p drive(Fiber.new { ["a", "b", "c"].map { |s| Fiber.yield(s); s * 2 } })
p drive_sort(Fiber.new { [3, 1, 2].sort { |x, y| Fiber.yield("cmp #{x} #{y}"); x <=> y } })

class Key
  attr_reader :n
  def initialize(n)
    Fiber.yield "init #{n}" if $yield_in_init
    @n = n
  end
  def <=>(o)
    Fiber.yield "<=> #{@n} #{o.n}"
    @n <=> o.n
  end
  def ==(o)
    Fiber.yield "== #{@n} #{o.n}"
    o.is_a?(Key) && @n == o.n
  end
  def eql?(o)
    Fiber.yield "eql? #{@n} #{o.n}"
    @n == o.n
  end
  def hash
    Fiber.yield "hash #{@n}"
    @n.hash
  end
  def to_s
    Fiber.yield "to_s #{@n}"
    "K#{@n}"
  end
  def inspect
    Fiber.yield "inspect #{@n}"
    "#<K #{@n}>"
  end
end

keys = [Key.new(2), Key.new(1), Key.new(3)]
p drive_sort(Fiber.new { keys.sort.map(&:n) })
p drive(Fiber.new { keys.index(Key.new(3)) })
p drive(Fiber.new { keys.include?(Key.new(1)) })
p drive(Fiber.new { [keys, keys] == [keys, keys.dup] })

# --- Hash: the key's hash and eql? in []=, [], key?, a literal; each
# (how often `hash` is called differs from CRuby: only the result is printed)
p drive(Fiber.new { h = {}; h[Key.new(1)] = "one"; h[Key.new(1)] = "uno"; [h.size, h[Key.new(1)]] }).last
p drive(Fiber.new { h = { Key.new(5) => "five", Key.new(6) => "six" }; h.key?(Key.new(6)) }).last
p drive(Fiber.new { r = []; { "a" => [1], "b" => [2] }.each { |k, v| r << Fiber.yield(k + v.inspect) }; r.size })

# --- to_s in an interpolation and in puts / join; inspect in p / Array#inspect
p drive(Fiber.new { "<#{Key.new(7)}>" })
p drive(Fiber.new { [Key.new(8), Key.new(9)].join("-") })
p drive(Fiber.new { [Key.new(10), [Key.new(11)]].inspect })
p drive(Fiber.new { { Key.new(12) => Key.new(13) }.inspect }).last

# --- initialize (Class#new), method_missing, Proc#call, &:sym, Comparable, Enumerable
$yield_in_init = true
p drive(Fiber.new { Key.new(20).n })
$yield_in_init = false

class Ghost
  def method_missing(name, *args)
    Fiber.yield "missing #{name}"
    [name, args]
  end
  def respond_to_missing?(*) = true
end
p drive(Fiber.new { Ghost.new.boo(1, "two") })
p drive(Fiber.new { pr = proc { |x| Fiber.yield("proc #{x}"); x + 1 }; pr.call(1) + pr.(2) + pr[3] })
p drive(Fiber.new { l = lambda { |x| Fiber.yield("lambda #{x}"); x * 2 }; [1, 2].map(&l) })

class Each
  include Enumerable
  def each
    yield Fiber.yield("each 1")
    yield Fiber.yield("each 2")
  end
end
p drive(Fiber.new { Each.new.map { |x| x.inspect } })
p drive(Fiber.new { Each.new.to_a.size })

# --- a block that yields, called through several builtins at once
p drive(Fiber.new {
  [[1, 2], [3]].each { |row| row.each { |x| 1.times { Fiber.yield("nested #{x}") } } }
  :nested_done
})

# --- break / next / an exception out of a builtin's block after it was suspended
p drive(Fiber.new { [1, 2, 3].each { |x| Fiber.yield("b#{x}"); break x * 100 if x == 2 } })
p drive(Fiber.new {
  begin
    1.step(9, 2) { |x| Fiber.yield("e#{x}"); raise "stop at #{x}" if x == 5 }
  rescue => e
    e.message
  ensure
    Fiber.yield "ensure"
  end
})
def find_it(a)
  a.each { |x| Fiber.yield("r#{x}"); return x.to_s if x > 1 }
  nil
end
p drive(Fiber.new { find_it([1, 2, 3]) })

# --- two fibers suspended inside builtins at once, resumed in turn
fa = Fiber.new { ["a1", "a2", "a3"].each { |s| Fiber.yield(s + "") }; :a }
fb = Fiber.new { 1.step(3) { |i| Fiber.yield("b#{i}") }; :b }
p (0...4).map { churn; [fa.resume, fb.resume] }

# --- the fiber allocates while the resumer is suspended inside a builtin's block
worker = Fiber.new { loop { Fiber.yield(churn) } }
p ["x", "y"].map { |s| worker.resume; s + s }
p({ "k" => "v" }.each { |k, v| worker.resume; v << k }.to_a)
p [5, 3, 4].sort { |x, y| worker.resume; x <=> y }

# --- a fiber made in a block, resumed after the block's method returned
def make
  local = "captured"
  Fiber.new { Fiber.yield(local + "1"); local + "2" }
end
m = make
churn
p [m.resume, (churn; m.resume)]

# --- deep recursion in a fiber is a SystemStackError there, not a crash
def down(n) = [1].each { down(n + 1) }
p Fiber.new {
  begin
    down(0)
  rescue SystemStackError => e
    e.class
  end
}.resume
def plain(n) = plain(n + 1) + 1
p Fiber.new {
  begin
    plain(0)
  rescue SystemStackError => e
    e.message
  end
}.resume
