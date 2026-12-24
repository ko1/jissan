# A signal of the process's own at every kind of place: the handler runs before `kill` returns.
def t(name)
  r = yield
  puts "#{name}: #{r.inspect}"
rescue SignalException => e
  puts "#{name}: #{e.class} #{e.message.inspect}"
end
$n = 0
trap(:USR1) { $n += 1 }
def fire = Process.kill(:USR1, $$)

t("while") { i = 0; s = 0; while i < 400; s += i; fire if i % 100 == 7; i += 1; end; [s, $n] }
def m(i) = i % 100 == 7 ? (fire; i) : i
t("method") { i = 0; s = 0; while i < 400; s += m(i); i += 1; end; [s, $n] }
t("times") { s = 0; 400.times { |i| s += i; fire if i % 100 == 7 }; [s, $n] }
t("map") { a = (0...400).to_a.map { |x| fire if x % 100 == 7; x * 2 }; [a.sum, $n] }
t("each") { s = 0; (0...400).to_a.each { |x| fire if x % 100 == 7; s += x }; [s, $n] }
t("float") { x = 0.5; i = 0; while i < 400; x = x * 1.01 + 0.25; fire if i % 100 == 7; i += 1; end; [x.round(6), $n] }
t("yield") { s = 0; f = ->(x) { fire if x % 100 == 7; x }; i = 0; while i < 400; s += f.call(i); i += 1; end; [s, $n] }

class Stop < StandardError; end
trap(:USR2) { raise Stop, "from the handler" }
def stop = Process.kill(:USR2, $$)
t("raise in while") do
  i = 0
  begin
    while true
      i += 1
      stop if i == 200
    end
  rescue Stop => e
    [e.message, i]
  end
end
t("ensure") do
  log = []
  i = 0
  begin
    begin
      while i < 1000
        i += 1
        stop if i == 300
      end
    ensure
      log << i
    end
  rescue Stop
    log << :rescued
  end
  log
end
t("in ensure") do
  log = []
  begin
    begin
      log << :body
    ensure
      log << :e1
      stop
      log << :never
    end
  rescue Stop
    log << :rescued
  end
  log
end
t("in initialize") do
  c = Class.new { attr_reader :a, :b; def initialize(k) = (@a = k; Process.kill(:USR1, $$) if k % 50 == 0; @b = k + 1) }
  s = 0
  200.times { |k| o = c.new(k); s += o.a * 2 + o.b }
  [s, $n]
end
t("times stopped") { r = []; begin; 400.times { |i| r << i if i % 100 == 0; stop if i == 250 }; rescue Stop; r << :s; end; r }
t("map stopped") { k = 0; begin; (0...400).to_a.map { |x| k = x; stop if x == 333; x }; rescue Stop; [k, :s]; end }
t("handler throws") { trap(:USR2) { throw :out, 42 }; catch(:out) { i = 0; while true; i += 1; stop if i == 99; end } }
t("handler in handler") do
  log = []
  trap(:USR2) { log << :a; Process.kill(:USR1, $$); log << [:b, $n > 0] }
  n = $n
  stop
  log << ($n - n)
  log
end
t("ivar changed by the handler") do
  o = Object.new
  o.instance_variable_set(:@stop, false)
  trap(:USR2) { o.instance_variable_set(:@stop, true) }
  o.instance_eval { k = 0; until @stop; k += 1; Process.kill(:USR2, $$) if k == 150; end; k }
end
t("redefinition by the handler") do
  c = Class.new { def v = 1 }
  o = c.new
  trap(:USR2) { c.class_eval { def v = 100 } }
  s = 0; i = 0
  while i < 200; s += o.v; stop if i == 99; i += 1; end
  s
end
t("shape changed by the handler") do
  c = Class.new { def initialize = @a = 1; def get = @a; def add = @z = 9 }
  os = Array.new(4) { c.new }
  trap(:USR2) { os.each(&:add); GC.start }
  s = 0; i = 0
  while i < 200; s += os[i % 4].get; stop if i == 99; i += 1; end
  [s, os[0].instance_variables]
end
t("frozen by the handler") do
  c = Class.new { def initialize = @a = 1; def set(x) = @a = x; def a = @a }
  o = c.new
  trap(:USR2) { o.freeze }
  i = 0
  begin; while i < 200; o.set(i); stop if i == 99; i += 1; end; rescue FrozenError; end
  [i, o.a]
end
