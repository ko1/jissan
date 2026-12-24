# How long an IO lives: a variable keeps it to the end of its frame, a collection closes what nothing refers to, and
# descriptors are not lost.
require "tmpdir"
$VERBOSE = nil
Dir.mktmpdir do |dir|
  Dir.chdir(dir) do
    # (the lock of a variable that is not read again)
    def busy = Array.new(400) { |i| i.to_s }.size
    def locked(n)
      lock = File.open("l#{n}", "w")
      lock.flock(File::LOCK_EX)
      busy
      GC.start
      busy
      g = File.open("l#{n}", "w")
      r = g.flock(File::LOCK_EX | File::LOCK_NB)
      g.close
      r
    end
    def make(n) = File.open(n, "w")
    def take(f) = f.flock(File::LOCK_EX)
    def by_methods(n)
      lock = make("m#{n}")
      take(lock)
      busy
      GC.start
      busy
      g = File.open("m#{n}", "w")
      r = g.flock(File::LOCK_EX | File::LOCK_NB)
      g.close
      r
    end
    p (1..12).map { |n| locked(n) }.uniq, (1..12).map { |n| by_methods(n) }.uniq
    in_block = [1].map { |n| f = File.open("b#{n}", "w"); f.flock(File::LOCK_EX); busy; GC.start; busy; File.open("b#{n}") { |g| g.flock(File::LOCK_SH | File::LOCK_NB) } }
    p in_block
    begin
      f = File.open("r", "w")
      f.flock(File::LOCK_EX)
      raise "x"
    rescue => e
      busy
      GC.start
      busy
      p File.open("r") { |g| g.flock(File::LOCK_SH | File::LOCK_NB) }
    end
    r, w = IO.pipe
    busy
    GC.start
    busy
    p IO.select([r], nil, nil, 0)

    # (written out when it is collected; CRuby's `-> { }.call` frames may keep one a while)
    40.times { |i| File.open("w#{i}", "w").write("abc") }
    20.times { busy }
    GC.start
    p (0...40).count { |i| File.size("w#{i}") == 3 } > 0

    # Not closed at the end of a block, but collected when there is no descriptor left.
    n = Dir.children("/proc/self/fd").size
    1_200.times { File.open("w0") }
    1_200.times { (File.open("w0") { raise "x" }) rescue 0; File.open("nope") rescue 0; File.read("w0") }
    GC.start
    p Dir.children("/proc/self/fd").size - n < 1_200

    # 0 to 2 are never closed; nor is one that the program keeps.
    3.times { IO.new(1); IO.new(0) }
    GC.start
    busy
    p File.exist?("/proc/self/fd/0"), File.exist?("/proc/self/fd/1")
    f = File.open("w0")
    3.times { IO.new(f.fileno, autoclose: false) }
    GC.start
    busy
    p f.read(1).size
    f = File.open("w0")
    g = IO.new(f.fileno)
    f.close
    begin
      g.close
    rescue SystemCallError => e
      p e.class
    end
  end
end
