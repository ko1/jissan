# A small method inlined into its caller, whose rare branch the interpreter finishes: the caller goes on
# in machine code with the shape tested again (docs/jit-opt.md 12), or leaves if that branch changed it.
# The branch has run without a change before; the value of the call and how often it ran are printed.
HOW = {
  calm: proc { 1 },
  remove: proc { remove_instance_variable(:@a) },
  freeze: proc { freeze },
  add: proc { 9.times { |i| instance_variable_set(:"@z#{i}", i) } },
  swap: proc { remove_instance_variable(:@a); @y = 5; @a = 60 },
}

class F
  attr_reader :log
  def initialize
    @a = 1; @b = 2; @c = 0; @log = []
  end
  def rare(x, how)
    @c += 1
    send(how) if x
    @c * 10
  end
  def none(x, how)
    send(how) if x
  end
  def give(x, how)
    yield @c
    send(how) if x
    @c += 1
  end
  def value(n, at, how)
    k = s = 0
    while k < n
      s += @a || 100
      y = rare(k == at, how)
      s += y + (@a || 1000) + @b
      @b = k
      k += 1
    end
    [s, y, k]
  end
  def dropped(n, at, how)
    k = s = 0
    while k < n
      s += @b
      rare(k == at, how)
      @b += 1
      s += @a || 100
      k += 1
    end
    [s, k]
  end
  def last(n, at, how)
    k = 0
    t = []
    while k < n
      x = @a
      y = none(k == at, how)
      t << (y ? y.class : nil) << @a << x << @b if k == at
      @c += 1
      k += 1
    end
    t
  end
  def block(n, at, how)
    k = s = 0
    while k < n
      s += @a || 100
      y = give(k == at, how) { |q| s += q + (@a || 1) }
      s += y + (@a || 1000)
      @b = s
      k += 1
    end
    [s, y]
  end
  def two(o, n, at, how)
    k = s = 0
    while k < n
      s += (@a || 7) + o.sum
      y = o.rare(k == at, how)
      s += y + (@a || 5) + o.sum
      @b = k
      k += 1
    end
    [s, y]
  end
  def sum = (@a || 50) + @b
  def show = instance_variables.map { |v| "#{v}=#{instance_variable_get(v)}" }.join(" ")
end

# (methods: `instance_eval` would give each object a class of its own)
HOW.each { |k, pr| F.define_method(:"do_#{k}", &pr) }

def try(o)
  yield.inspect
rescue FrozenError => e
  e.class.to_s
end

%i[value dropped last block].each do |m|
  # one of 40 calls takes the branch: seldom enough for the method to stay inlined
  30.times { |i| F.new.send(m, 40, i % 40, :do_calm) }
  HOW.each_key do |name|
    how = :"do_#{name}"
    [0, 1, 20, 39].each do |at|
      o = F.new
      r = try(o) { o.send(m, 40, at, how) }
      puts "#{m} #{name} #{at}: #{r} | #{o.show}"
    end
    6.times { |i| F.new.send(m, 40, i, :do_calm) }
  end
end
30.times { |i| F.new.two(F.new, 40, i % 40, :do_calm) }
HOW.each_key do |name|
  how = :"do_#{name}"
  [false, true].each do |same|
    [0, 1, 20].each do |at|
      o = F.new
      q = same ? o : F.new
      r = try(o) { o.two(q, 40, at, how) }
      puts "two #{name} #{same} #{at}: #{r} | #{o.show} | #{q.show}"
    end
  end
  6.times { |i| F.new.two(F.new, 40, i, :do_calm) }
end
