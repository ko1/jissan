# gen.rb SEED: a program of Threads whose output does not depend on the order they run in (docs/threads.md 9).
#
# Every program ends with lines that say what must hold however the Threads were switched: no update of a counter
# under a lock is lost, what went into a Queue came out once and in order for each producer, every `ensure` ran once,
# a Thread that was killed did not go past the kill, all of them ended.  CRuby prints the same.
seed = Integer(ARGV[0])
R = Random.new(seed)
def pick(*a) = a[R.rand(a.size)]
def n(a, b) = R.rand(a..b)

$n = 0
def id = $n += 1

# Work between two steps: nothing, a loop, a pass, a short sleep, a Fiber, garbage.
def work
  pick("", "", "#{n(1, 60)}.times { }", "Thread.pass", "sleep 0.000#{n(1, 5)}", "k = 0; k += 1 while k < #{n(1, 400)}",
       "Array.new(#{n(1, 50)}) { |j| \"g\#{j}\" }", "Fiber.new { Fiber.yield 1; 2 }.then { |f| f.resume; Thread.pass; f.resume }",
       "[3, 1, 2].sort { |a, b| Thread.pass if a == 1; a <=> b }", "begin; raise \"w\"; rescue; Thread.pass; end", "\"a,b\".split(\",\").map(&:to_sym)")
end

def counter
  i = id
  lock = pick("m", "mon", "sq")
  th, k = n(2, 5), n(3, 25)
  body = case lock
         when "m" then "m#{i}.synchronize { v = c#{i}; #{work}; c#{i} = v + 1 }"
         when "mon" then "m#{i}.synchronize { m#{i}.synchronize { v = c#{i}; #{work}; c#{i} = v + 1 } }"
         else "m#{i}.push(1); v = c#{i}; #{work}; c#{i} = v + 1; m#{i}.pop"
         end
  make = { "m" => "Mutex.new", "mon" => "Monitor.new", "sq" => "SizedQueue.new(1)" }[lock]
  <<~S
    m#{i} = #{make}
    c#{i} = 0
    t#{i} = #{th}.times.map { Thread.new { #{k}.times { #{work}; #{body} } } }
    checks << -> { t#{i}.each(&:join); "counter #{i} \#{c#{i} == #{th * k}}" }
  S
end

def pipeline
  i = id
  pr, co, k = n(1, 4), n(1, 4), n(1, 30)
  q = pick("Queue.new", "SizedQueue.new(#{n(1, 4)})")
  stop = pick(:close, :marks)
  <<~S
    q#{i} = #{q}
    got#{i} = Array.new(#{co}) { [] }
    p#{i} = #{pr}.times.map { |w| Thread.new { #{k}.times { |j| #{work}; q#{i} #{pick("<<", ".push")} [w, j] } } }
    r#{i} = #{co}.times.map { |w| Thread.new { while (x = q#{i}.pop#{pick("", "(timeout: 20)")}) && x != :end; got#{i}[w] << x; #{work}; end } }
    checks << -> {
      p#{i}.each(&:join)
      #{stop == :close ? "q#{i}.close" : "#{co}.times { q#{i} << :end }"}
      r#{i}.each(&:join)
      all = got#{i}.flatten(1)
      ordered = got#{i}.all? { |g| g.group_by(&:first).values.all? { |l| l == l.sort } }
      "pipeline #{i} \#{all.size == #{pr * k} && all.uniq.size == all.size && ordered} \#{q#{i}.empty?} \#{q#{i}.num_waiting}"
    }
  S
end

def condition
  i = id
  th = n(1, 5)
  how = pick(:mutex, :monitor)
  wake = pick("signal", "broadcast")
  m, c = how == :mutex ? ["Mutex.new", "ConditionVariable.new"] : ["Monitor.new", "m#{i}.new_cond"]
  wait = how == :mutex ? "v#{i}.wait(m#{i}#{pick("", ", 0.001")})" : "v#{i}.wait#{pick("", "(0.001)")}"
  <<~S
    m#{i} = #{m}
    v#{i} = #{c}
    turn#{i} = 0
    out#{i} = []
    t#{i} = #{th}.times.map { |w| Thread.new { m#{i}.synchronize { #{wait} until turn#{i} == w; out#{i} << w; #{work}; turn#{i} += 1; v#{i}.broadcast } } }
    checks << -> { m#{i}.synchronize { v#{i}.#{wake} }; t#{i}.each(&:join); "condition #{i} \#{out#{i}}" }
  S
end

# A Thread that others kill or raise in, anywhere; its ensures run once.
def victims
  i = id
  th = n(1, 5)
  wait = pick("sleep", "Queue.new.pop", "Mutex.new.tap(&:lock).sleep", "loop { }", "loop { #{work} }", "sleep 30", "Thread.stop", "Thread.new { sleep }.join", "IO.pipe[0].read")
  kill = pick("kill", "raise(ArgumentError, \"v\")")
  mask = R.rand(3) == 0
  inner = "begin; #{work}; #{wait}; ensure; #{work}; e#{i}[w] += 1; end; past#{i} << w"
  inner = "Thread.handle_interrupt(Object => :never) { #{work}; begin; Thread.handle_interrupt(Object => #{pick(":immediate", ":on_blocking")}) { on#{i} << w; sleep }; ensure; #{work}; e#{i}[w] += 1; end }; past#{i} << w" if mask
  <<~S
    e#{i} = [0] * #{th}
    past#{i} = []
    on#{i} = Queue.new
    t#{i} = #{th}.times.map { |w| Thread.new { Thread.current.report_on_exception = false; begin; #{mask ? "" : "on#{i} << w; "}#{inner}; ensure; e#{i}[w] += 10; end } }
    checks << -> {
      #{th}.times { on#{i}.pop }
      t#{i}.each { |t| #{work}; t.#{kill} }
      r = t#{i}.map { |t| begin; t.value.inspect; rescue ArgumentError => x; x.message; end }
      "victims #{i} \#{r} \#{past#{i}} \#{t#{i}.map(&:alive?)} \#{e#{i}.all? { |x| x == 11 }}"
    }
  S
end

# Threads killed while they wait for a lock or an item: what they were woken for goes to another.
def losers
  i = id
  k, l = n(1, 4), n(1, 4)
  if R.rand(2) == 0
    <<~S
      m#{i} = #{pick("Mutex", "Monitor")}.new
      done#{i} = 0
      m#{i}.#{"enter"}  if Monitor === m#{i}
      m#{i}.lock if Mutex === m#{i}
      l#{i} = #{l}.times.map { Thread.new { m#{i}.synchronize { #{work} } } }
      w#{i} = #{k}.times.map { Thread.new { m#{i}.synchronize { #{work}; done#{i} += 1 } } }
      Thread.pass
      Monitor === m#{i} ? m#{i}.exit : m#{i}.unlock
      l#{i}.each(&:kill)
      checks << -> { (l#{i} + w#{i}).each(&:join); "losers #{i} \#{done#{i}} \#{Mutex === m#{i} ? m#{i}.locked? : m#{i}.mon_locked?}" }
    S
  else
    <<~S
      q#{i} = Queue.new
      got#{i} = []
      l#{i} = #{l}.times.map { Thread.new { begin; x = nil; Thread.handle_interrupt(Object => :on_blocking) { x = q#{i}.pop; got#{i} << x }; sleep; end } }
      w#{i} = #{k}.times.map { Thread.new { (x = q#{i}.pop) == :end ? nil : got#{i} << x } }
      #{work}
      #{k}.times { |j| q#{i} << j }
      l#{i}.each(&:kill)
      l#{i}.each(&:join)
      checks << -> { #{k}.times { q#{i} << :end }; w#{i}.each(&:join); "losers #{i} \#{got#{i}.sort == [*0...#{k}]}" }
    S
  end
end

def locals
  i = id
  <<~S
    t#{i} = #{n(2, 5)}.times.map { |w| Thread.new { "x\#{w}" =~ /\\d/; Thread.current[:a] = w; $_ = "l\#{w}"; #{work}; #{work}; Fiber.new { Thread.current[:a] = 9; #{work}; Thread.current[:a] }.resume; [$~[0].to_i, Thread.current[:a], $_] } }
    checks << -> { "locals #{i} \#{t#{i}.map(&:value)}" }
  S
end

def pipes
  i = id
  k = n(1, 20)
  <<~S
    a#{i}, b#{i} = IO.pipe
    w#{i} = Thread.new { #{k}.times { |j| #{work}; b#{i}.puts "l\#{j}" * #{pick(1, 10, 3000)} }; b#{i}.close }
    r#{i} = Thread.new { s = 0; while (l = a#{i}.gets); s += l.size; #{work}; end; s }
    checks << -> { w#{i}.join; "pipes #{i} \#{r#{i}.value}" }
  S
end

def timeouts
  i = id
  <<~S
    t#{i} = #{n(1, 3)}.times.map { Thread.new { begin; Timeout.timeout(0.0#{n(1, 9)}) { #{pick("loop { }", "sleep", "loop { #{work} }", "Queue.new.pop")} }; rescue Timeout::Error => e; e.message; end } }
    checks << -> { "timeouts #{i} \#{t#{i}.map(&:value).uniq}" }
  S
end

# Threads that only compute until another, which sleeps or waits for a pipe, says so.
def spinners
  i = id
  wait = pick("sleep 0.00#{n(1, 9)}", "x#{i}.gets", "Queue.new.pop(timeout: 0.00#{n(1, 9)})", "`echo a`", "3.times { sleep 0.001 }")
  <<~S
    x#{i}, y#{i} = IO.pipe
    stop#{i} = false
    s#{i} = #{n(1, 3)}.times.map { Thread.new { k = 0; #{pick("k += 1 until stop#{i}", "loop { k += 1; break if stop#{i} }", "until stop#{i}; #{work}; end")}; :stopped } }
    checks << -> { y#{i}.puts "go"; #{wait}; stop#{i} = true; "spinners #{i} \#{s#{i}.map(&:value).uniq}" }
  S
end

# Finalizers and weak maps while others run: each finalizer at most once, what is held stays.
def weak
  i = id
  th, k = n(1, 4), n(5, 60)
  <<~S
    ran#{i} = Hash.new(0)
    kept#{i} = Array.new(#{n(1, 9)}) { |j| "k\#{j}" }
    wm#{i} = ObjectSpace::WeakMap.new
    wk#{i} = ObjectSpace::WeakKeyMap.new
    kept#{i}.each { |x| wm#{i}[x] = x; wk#{i}[x] = [x] }
    t#{i} = #{th}.times.map { |w| Thread.new { #{k}.times { |j| o = "o\#{w}.\#{j}"; m = o.dup; ObjectSpace.define_finalizer(o, ->(_) { ran#{i}[m] += 1; #{pick("", "Thread.pass", "Array.new(9) { |z| z.to_s }")} }); wm#{i}[o] = m; wk#{i}[o] = m; #{work} }; GC.start if w == 0 } }
    checks << -> { t#{i}.each(&:join); GC.start; "weak #{i} \#{ran#{i}.values.uniq - [1]} \#{kept#{i}.all? { |x| wm#{i}[x].equal?(x) && wk#{i}[x.dup] == [x] }}" }
  S
end

# Fiber#kill, in Threads that are killed or not.
def fibers
  i = id
  <<~S
    log#{i} = []
    t#{i} = #{n(1, 4)}.times.map { |w| Thread.new { f = Fiber.new { begin; Fiber.yield 1; #{work}; Fiber.yield 2; ensure; #{work}; log#{i} << w; end }; f.resume; #{pick("f.resume", "")}; #{work}; f.kill; [f.alive?, begin; f.resume; rescue FiberError; :dead; end] } }
    checks << -> { r = t#{i}.map(&:value).uniq; "fibers #{i} \#{r} \#{log#{i}.sort == [*0...t#{i}.size]}" }
  S
end

KINDS = %i[weak fibers spinners counter counter pipeline pipeline condition victims victims losers losers locals pipes timeouts]
puts "require \"monitor\"; require \"timeout\"", "$stdout.sync = true", "checks = []"
n(2, 7).times { puts send(KINDS[R.rand(KINDS.size)]) }
puts "checks.each { |c| puts c.call }", "puts \"end \#{(Thread.list - [Thread.current]).count { |t| t.name != \"Timeout stdlib thread\" && t.status != \"sleep\" }}\""
