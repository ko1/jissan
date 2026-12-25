# A variable keeps its object until it is assigned again or its frame ends, also when nothing reads it any more: seen by a
# lock that goes when its File is collected.
require "tmpdir"
$VERBOSE = nil
def busy = Array.new(300) { |i| i.to_s }.size
def held?(n) = File.open(n) { |g| g.flock(File::LOCK_SH | File::LOCK_NB) } == false
def churn = (busy; GC.start; busy)
def make(n) = File.open(n, "w")
def take(f) = f.flock(File::LOCK_EX)

# assigned and never read; the File comes from a method
def only_assigned(n)
  lock = make("a#{n}")
  take(lock)
  churn
  held?("a#{n}")
end
# the first goes when the second is assigned: only the second is asked for
def assigned_again(n)
  lock = make("b#{n}")
  take(lock)
  lock = make("c#{n}")
  take(lock)
  churn
  held?("c#{n}")
end
def on_paths(n)
  lock = nil
  if n.odd?
    lock = make("d#{n}")
    take(lock)
  else
    lock = make("d#{n}").tap { |f| take(f) }
  end
  x = n.to_s + "x"
  churn
  [held?("d#{n}"), x.size > 0]
end
def in_a_loop(n)
  r = []
  i = 0
  while i < 3
    lock = make("e#{n}_#{i}")
    take(lock)
    churn
    r << held?("e#{n}_#{i}")
    i += 1
  end
  r.uniq
end
def past_a_rescue(n)
  lock = make("f#{n}")
  take(lock)
  begin
    raise "x" if n > 0
    1
  rescue
    churn
  ensure
    churn
  end
  held?("f#{n}")
end
def read_by_a_block(n)
  lock = make("g#{n}")
  get = -> { lock }
  take(lock)
  churn
  [held?("g#{n}"), get.arity]
end
def a_parameter(lock, n)
  take(lock)
  churn
  held?("h#{n}")
end
# nil, or another value, in place of it: it goes
def dropped(n)
  lock = make("k#{n}")
  take(lock)
  lock = nil
  churn
  held?("k#{n}")
end
def replaced(n)
  lock = make("l#{n}")
  take(lock)
  lock = n.to_s
  churn
  [held?("l#{n}"), lock.size > 0]
end
def another_name(n)
  lock = make("n#{n}")
  other = lock
  take(lock)
  lock = nil
  churn
  held?("n#{n}")
end
Dir.mktmpdir do |dir|
  Dir.chdir(dir) do
    t = 40
    p (1..t).map { |n| only_assigned(n) }.uniq
    p (1..t).map { |n| assigned_again(n) }.uniq
    p (1..t).map { |n| on_paths(n) }.uniq
    p (1..t / 2).map { |n| in_a_loop(n) }.uniq
    p (1..t).map { |n| past_a_rescue(n) }.uniq
    p (1..t).map { |n| read_by_a_block(n) }.uniq
    p (1..t).map { |n| a_parameter(make("h#{n}"), n) }.uniq
    p (1..t).map { |n| lock = make("i#{n}"); take(lock); churn; held?("i#{n}") }.uniq
    p (1..t).map { |n| dropped(n) }.uniq, (1..t).map { |n| replaced(n) }.uniq, (1..t).map { |n| another_name(n) }.uniq
    top = make("j")
    take(top)
    churn
    p held?("j")
    top = nil
    churn
    p held?("j")
    r, w = IO.pipe
    churn
    p IO.select([r], nil, nil, 0)
  end
end
