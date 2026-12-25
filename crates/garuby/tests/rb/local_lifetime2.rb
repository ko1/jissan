# A variable keeps its object: one assigned later, one that branches give, one whose value a loop makes again, and those of a
# method in line in machine code.
require "tmpdir"
$VERBOSE = nil

# f2_later_name
Dir.mktmpdir do |dir|
  Dir.chdir(dir) do
    def held?(n) = File.open(n) { |g| g.flock(File::LOCK_SH | File::LOCK_NB) } == false
    def locked(n) = (f = File.open(n, "w"); f.flock(File::LOCK_EX); f)
    def f
      lock = locked("a")
      new = locked("b")   # also the value of `lock`, but only from the last line on
      GC.start
      r = held?("a")
      lock = new
      r
    end
    p f
  end
end

# f3_joined
Dir.mktmpdir do |dir|
  Dir.chdir(dir) do
    def held?(n) = File.open(n) { |g| g.flock(File::LOCK_SH | File::LOCK_NB) } == false
    def locked(n) = (f = File.open(n, "w"); f.flock(File::LOCK_EX); f)
    def ternary(t) = (lock = t ? locked("a") : locked("b"); GC.start; held?(t ? "a" : "b"))
    def orr(o) = (lock = o || locked("c"); GC.start; held?("c"))
    def iff(t)
      lock = if t then locked("d") end
      GC.start
      held?("d")
    end
    def resc
      lock = begin
        locked("e")
      rescue SystemCallError
        nil
      end
      GC.start
      held?("e")
    end
    def oreq
      lock = nil
      lock ||= locked("g")
      GC.start
      held?("g")
    end
    p ternary(true), ternary(false), orr(nil), iff(true), resc, oreq
  end
end

# f4_forms
Dir.mktmpdir do |dir|
  Dir.chdir(dir) do
    $VERBOSE = nil
    $n = 0
    def held?(n) = File.open(n) { |g| g.flock(File::LOCK_SH | File::LOCK_NB) } == false
    def lk = (f = File.open("l#{$n += 1}", "w"); f.flock(File::LOCK_EX); f)
    def n = "l#{$n}"
    def gc = (Array.new(50) { |i| i.to_s }; GC.start; Array.new(50) { |i| i.to_s }; GC.start)
    def c1 = (l = lk; 1.times { l.fileno }; gc; held?(n))
    def c2 = (l = lk; pr = -> { l.fileno }; pr.call; pr = nil; gc; held?(n))
    def c3 = (1.times { l = lk; [1].each { l.fileno }; gc; return held?(n) })
    def c4(l) = (gc; held?(n))
    def c5(l = lk) = (gc; held?(n))
    def c6(l: lk) = (gc; held?(n))
    def c7(*r) = (gc; held?(n))
    def c8(**r) = (gc; held?(n))
    def c9 = (l, m = lk, 2; gc; held?(n))
    def c10 = (l, m = [lk, 2]; gc; held?(n))
    def c11 = (a, (l, m) = 1, [lk, 2]; gc; held?(n))
    def c12
      for l in [lk]; end
      gc; held?(n)
    end
    def c13
      case [lk, 1]
      in [l, 1] then gc
      end
      held?(n)
    end
    def c14 = ([lk].each { |l| gc; return held?(n) })
    def c15 = ([[lk, 1]].each { |l, m| gc; return held?(n) })
    def c16 = (l = lk; b = binding; b = nil; gc; held?(n))
    def c17
      begin
        raise(Class.new(StandardError) { define_method(:x) { @l }; def initialize = @l = lk })
      rescue => l
        gc
        held?(n)
      end
    end
    def c18
      l = lk
      begin
        raise "x"
      rescue
        m = 1
      else
        m = 2
      end
      gc
      held?(n)
    end
    def c19 = (if (l = lk) then gc end; held?(n))
    def c20 = (l = m = lk; gc; held?(n))
    def c21 = (l = lk; l2 = l; l = nil; gc; held?(n))
    def c22 = (l = lk; eval("1"); gc; held?(n))
    def c23 = (l = (raise "x" rescue lk); gc; held?(n))
    def c24 = (l = lk.itself; gc; held?(n))
    def c25 = (l = lk.tap { }; gc; held?(n))
    def c26 = (l = (lk and lk); gc; held?(n))
    def c27 = (l = lk while l.nil?; gc; held?(n))
    def c28 = (l = nil; [1].each { l = lk }; gc; held?(n))
    def c29 = (yield lk)
    def c30 = c29 { |l| gc; held?(n) }
    def c31 = (define_singleton_method(:zz) { l = lk; gc; held?(n) }; zz)
    def c32(&b) = (l = lk; instance_exec { 1 }; gc; held?(n))
    def c33 = (l = lk; catch(:a) { throw :a }; gc; held?(n))
    def c34 = (l = lk; Fiber.new { gc; Fiber.yield 1; gc }.tap(&:resume).resume; held?(n))
    def c35 = Fiber.new { l = lk; Fiber.yield 1; held?(n) }.then { |f| f.resume; gc; f.resume }
    def c36 = Enumerator.new { |y| l = lk; y << 1; y << held?(n) }.then { |e| e.next; gc; e.next }
    def c37 = (/(?<l>a)/ =~ "a"; l = lk; gc; held?(n))
    def c38 = (l = lk; x = l.then { 3 }; [x].map { |z| gc; z }; held?(n))
    def c39 = (l = [lk]; l = l[0]; gc; held?(n))
    def c40 = (@x = lk; l = @x; @x = nil; gc; held?(n))
    def all
      r = (1..40).to_h do |i|
        [i, i == 29 ? true : case i when 4 then c4(lk) when 7 then c7(lk) when 8 then c8(a: lk) else __send__("c#{i}") end]
      end
      r.reject { |_, v| v == true }.keys
    end
    r = Hash.new(0)
    8.times { all.each { |k| r[k] += 1 } }
    p r
  end
end

# f5_param_first
Dir.mktmpdir do |dir|
  Dir.chdir(dir) do
    def held?(n) = File.open(n) { |g| g.flock(File::LOCK_SH | File::LOCK_NB) } == false
    def locked(n) = (f = File.open(n, "w"); f.flock(File::LOCK_EX); f)
    def hand_over_hand
      r = []
      cur = locked("n0")
      i = 1
      while i < 4
        nxt = locked("n#{i}")
        GC.start
        r << held?("n#{i - 1}")
        cur = nxt
        i += 1
      end
      r
    end
    p hand_over_hand
  end
end

# f1_inline_lock
Dir.mktmpdir do |dir|
  Dir.chdir(dir) do
    $r = Hash.new(0)
    def held?(n) = File.open(n) { |g| g.flock(File::LOCK_SH | File::LOCK_NB) } == false
    def work(a, b, c, d, e, f) = [a, b, c, d, e, f].size + (a > 0 ? work(a - 1, 1, 2, 3, 4, 5) : 0)
    class Job
      def initialize = @lock = nil
      def open(n) = (@lock = File.open(n, "w"); @lock.flock(File::LOCK_EX); nil)
      def run(n, last)
        lock = @lock
        @lock = nil
        return [GC.start, $r[held?(n)] += 1].size if last
        0
      end
    end
    def drive(j, k)
      i = 0
      while i < 100
        n = "l#{k}_#{i}"
        j.open(n)
        work(3, 1, 2, 3, 4, 5)
        j.run(n, i % 50 == 49 ? true : nil)
        i += 1
      end
    end
    j = Job.new
    20.times { |k| drive(j, k) }
    p $r
  end
end

# lf2
Dir.mktmpdir do |dir|
  Dir.chdir(dir) do
    $rd = {}
    $id = 0
    def mk = (a = IO.pipe; $rd[$id += 1] = a[0]; a[1])
    def gone?(i) = $rd[i].read_nonblock(1, exception: false).nil?
    def ck(i) = (GC.start; $o << (i.nil? || !gone?(i)))
    def f(x)
      a = c = nil
      sc = nil
      t = 0
      while t < 3
        t += 1
        ck(sc)
        i = 0
        while i < 3
          i += 1
          ck(sc)
          a = mk
        end
        c = a; sc = $id
        ck(sc)
      end
      x
    end
    $o = []
    5.times { |n| f(n) }
    p $o.tally
  end
end

# lf3
Dir.mktmpdir do |dir|
  Dir.chdir(dir) do
    $rd = {}
    $id = 0
    def nid = $id += 1
    def mk(i) = (a = IO.pipe; $rd[i] = a[0]; a[1])
    def gone?(i) = $rd[i].read_nonblock(1, exception: false).nil?
    def ck(i) = (GC.start; $o << (i.nil? || !gone?(i)))
    def m1(n)
      b = nil; sb = nil; k = nil; x = n
      i = 0
      while i < 3
        i += 1
        ck(sb)
        b = (x += 1) > 3 ? mk(k = nid) : mk(k = nid); sb = k
      end
      ck(sb)
      x
    end
    $o = []
    6.times { |n| m1(n) }
    p $o.tally
  end
end
