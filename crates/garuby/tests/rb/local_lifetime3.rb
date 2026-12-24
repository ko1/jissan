# A value that gets its variable only after something else ran; one literal for several variables; and a child's number that
# it does not have.
require "tmpdir"

# f6_late_assign
Dir.mktmpdir do |dir|
  Dir.chdir(dir) do
    $VERBOSE = nil
    $n = 0
    def held?(n) = File.open(n) { |g| g.flock(File::LOCK_SH | File::LOCK_NB) } == false
    def lk = (f = File.open("l#{$n += 1}", "w"); f.flock(File::LOCK_EX); f)
    def n = "l#{$n}"
    def gc(*a) = (Array.new(50) { |i| i.to_s }; GC.start; 1)
    def add(a, b) = a + b
    def c1 = (l = begin; lk; ensure; gc; end; held?(n))
    def c2 = (l = begin; lk; ensure; add(1, 2); end; gc; held?(n))
    def c3 = (l, m = lk, gc; held?(n))
    def c4 = (l, m = lk, gc(1, 2, 3); held?(n))
    def c5 = (l, m, o = lk, gc(1, 2), [gc, gc(1)]; held?(n))
    def c6 = (l, @q = lk, gc(1, 2); held?(n))
    def c7 = (l = begin; lk; ensure; begin; raise "x"; rescue; gc; end; end; held?(n))
    def c8
      l = begin
        begin
          lk
        ensure
          gc(1)
        end
      ensure
        gc(2, 3)
      end
      held?(n)
    end
    def c9 = (l = [lk, gc(1, 2)].first; gc; held?(n))
    def c10 = (l = begin; lk; ensure; [1].each { |x| gc(x) }; end; held?(n))
    def c11(x = nil)
      l = if x.nil? then begin; lk; ensure; gc(1); end else lk end
      gc
      held?(n)
    end
    def c12 = (l, m = lk, (gc; nil); gc; held?(n))
    def c13 = (h = {}; l, h[gc(1)] = lk, 2; gc; held?(n))
    def c14 = (l = m = begin; lk; ensure; gc(1); end; held?(n))
    def c15 = (i = 0; r = true; while i < 3; l = begin; lk; ensure; gc(1); end; r &&= held?(n); i += 1; end; r)
    def c16 = ((l, m), o = [lk, gc(1)], gc(2); held?(n))
    def c17
      l = begin
        lk
      rescue IOError
        nil
      else
        lk
      ensure
        gc(1)
      end
      held?(n)
    end
    def c18 = (1.times { l = begin; lk; ensure; gc(1); end; return held?(n) })
    def c19 = (l = begin; lk; ensure; $g = gc(1); end; gc(4); add(3, 4); held?(n))
    r = Hash.new(0)
    6.times { (1..19).each { |i| r[i] += 1 unless __send__("c#{i}") } }
    p r
  end
end

# r3_two_nil
Dir.mktmpdir do |dir|
  Dir.chdir(dir) do
    $VERBOSE = nil
    $n = 0
    def held?(n) = File.open(n) { |g| g.flock(File::LOCK_SH | File::LOCK_NB) } == false
    def lk = (f = File.open("l#{$n += 1}", "w"); f.flock(File::LOCK_EX); f)
    def gc = (3.times { GC.start; Array.new(50) { |i| i.to_s } }; GC.start)
    def two = [held?("l#{$n - 1}"), held?("l#{$n}")]
    def chain = (a = lk; b = lk; a = b = nil; gc; two)
    def apart = (a = lk; b = lk; a = nil; b = nil; gc; two)
    def multi = (a = lk; b = lk; a, b = nil, nil; gc; two)
    def used = (a = lk; b = lk; a.fileno; b.fileno; a = b = nil; gc; two)
    def other = (a = lk; b = lk; a = b = "x" * 3; gc; two)
    def handed = (a = lk; b = lk; a = b; gc; held?("l#{$n - 1}"))
    def param(a) = (a = nil; gc; held?("l#{$n}"))
    def go = param(lk)
    puts %i[chain apart multi used other handed].map { |m| "#{m} #{__send__(m).inspect}" }
  end
end

# q_child_n
Dir.mktmpdir do |dir|
  Dir.chdir(dir) do
    $VERBOSE = nil
    IO.pipe.each(&:close)
    (3..6).each do |n|
      t = Process.clock_gettime(1)
      r = begin
        pid = spawn("sleep 0.5; echo hello >&2", err: [:child, n])
        a = Process.clock_gettime(1) - t > 0.4
        Process.wait pid
        [:started, $?.exitstatus, a ? "spawn waited for the child's end" : "at once"]
      rescue SystemCallError, ArgumentError => e
        e.class
      end
      p [n, r]
      STDOUT.flush
    end
  end
end
