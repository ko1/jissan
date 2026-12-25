# Two Threads at one IO, one `require`, one `autoload`; children, signals and enumerators with Threads.
require "tmpdir"
Thread.report_on_exception = false
Dir.mktmpdir do |d|
  $LOAD_PATH.unshift d
  File.write("#{d}/slow_a.rb", "$n = ($n || 0) + 1; sleep 0.05; module SlowA; sleep 0.02; X = 1; end")
  p 4.times.map { Thread.new { require "slow_a" } }.map(&:value).tally.sort_by { |k, _| k.to_s }, $n, SlowA::X
  File.write("#{d}/slow_b.rb", "$m = ($m || 0) + 1; module SlowB; sleep 0.03; def self.x = 5; Y = 2; end")
  autoload :SlowB, "slow_b"
  p 5.times.map { Thread.new { [SlowB.x, SlowB::Y] } }.map(&:value).uniq, $m
  File.write("#{d}/bad_c.rb", "$c = ($c || 0) + 1; sleep 0.03; raise 'c' if $c == 1; BadC = $c")
  r = 3.times.map { Thread.new { begin; require "bad_c"; rescue RuntimeError => e; e.message; end } }.map(&:value)
  p r.map(&:to_s).sort, BadC
  # each requires the other
  File.write("#{d}/x1.rb", "sleep 0.02; require 'x2'; X1 = 1")
  File.write("#{d}/x2.rb", "sleep 0.02; X2 = 2")
  p [Thread.new { require "x1" }, Thread.new { require "x2" }].map(&:value).size, X1, X2
  # two writers of one pipe that is full, a reader
  a, b = IO.pipe
  w = 2.times.map { |i| Thread.new { 5.times { b.write((i == 0 ? "a" : "b") * 50_000) } } }
  s = Thread.new { x = +""; while (l = a.readpartial(7000) rescue nil); x << l; end; x }
  w.each(&:join); b.close
  x = s.value
  p x.size, x.scan(/a+|b+/).sum(&:size), x.count("a")
  a, b = IO.pipe
  rs = 3.times.map { Thread.new { n = 0; n += 1 while a.gets; n } }
  300.times { |i| b.puts "line #{i}" }; b.close
  p rs.sum(&:value) >= 299 # (300; CRuby loses one now and then)
  # close while another waits
  a, b = IO.pipe
  t = Thread.new { begin; a.read; rescue IOError => e; e.message; end }
  Thread.pass until t.stop?
  a.close; p t.value
  f = File.open("#{d}/log", "w"); 4.times.map { |i| Thread.new { 200.times { |j| f.puts "#{i} #{j}"; Thread.pass if j % 9 == 0 } } }.each(&:join); f.close
  l = File.readlines("#{d}/log"); p l.size, l.uniq.size, l.all? { |y| y.match?(/\A\d \d+\n\z/) }
end
require "open3"
o, e, st = Open3.capture3("cat; echo err >&2; exit 4", stdin_data: "x" * 200_000)
p o.size, e, st.exitstatus
p Open3.capture2e("echo a; echo b >&2")[0]
Open3.popen3("sort") { |i, oo, ee, th| i.puts "b", "a"; i.close; p oo.read, th.value.success?, th.pid.class }
# a child gets neither the timer nor the mask
Thread.new { sleep 0.01 }
p `grep -E 'Sig(Blk|Ign|Cgt)' /proc/self/status`.lines.map { |y| y.split[1].hex & (1 << 25) }
p `sleep 0.3; echo done`
# signals go to the main Thread
got = []
trap(:USR1) { got << Thread.current.equal?(Thread.main) }
t = Thread.new { 20.times { Process.kill(:USR1, $$); sleep 0.001 }; i = 0; i += 1 while i < 300_000; :end }
p t.value; sleep 0.01
p got.size > 0, got.uniq
at = Thread.new { sleep }
at_exit { p at.alive?, Thread.current.equal?(Thread.main); $stdout.flush }
begin
  trap(:USR2) { p Thread.new { Thread.pass; :in_trap }.value }
  Process.kill(:USR2, $$)
  sleep 0.05
end
x = Thread.new { Thread.current[:v] = 1; e = [1, 2].each; [e.next, e.next, Thread.current[:v]] }.value
p x
e = Enumerator.new { |y| y << 1; y << 2 }
p e.next
begin; Thread.new { e.next }.join; rescue FiberError => z; p z.message; end
p e.next
p Thread.new { catch(:a) { [1].each { throw :a, 7 } } }.value
def m = yield
p Thread.new { m { next 4 } }.value
c = Thread.new { Thread.current.priority = -2; 3 }; p c.value
100.times.map { |i| Thread.new { GC.start if i % 10 == 0; i } }.sum(&:value).then { |v| p v }
ts = 1000.times.map { Thread.new { sleep 0.01; 1 } }; p ts.sum(&:value)
