# IO: a handler that raises in close and in the open of a FIFO, a full pipe that is collected, the dup of a popen that is, a
# reopen on what was read ahead, sizes that no memory has.
require "tmpdir"
$VERBOSE = nil

# a_closeexc
Dir.mktmpdir do |dir|
  Dir.chdir(dir) do
    r, w = IO.pipe
    w.sync = false
    w.write("a" * 5000)
    f = w.dup; f.sync = true
    # (full to the last byte: how much that is depends on the machine)
    n = 5000
    [4096, 1].each { |k| begin; loop { n += f.write_nonblock("b" * k) }; rescue IO::WaitWritable; end }
    f.close
    w.write("END")
    $in = false
    trap("USR1") { ($in = false; raise "stop") if $in }
    pid = spawn("i=0; while [ ! -e over ] && [ $i -lt 400 ]; do sleep 0.05; kill -USR1 #{$$} 2> /dev/null || exit 0; i=$((i+1)); done")
    begin; $in = true; w.close; rescue => e; p e.message; end
    p w.closed?
    File.write("over", "")
    Process.wait pid
    got = +""
    begin; loop { got << r.read_nonblock(100000) }; rescue IO::WaitReadable, EOFError; end
    begin; w.close; rescue => e; p e.class; end
    begin; loop { got << r.read_nonblock(100000) }; rescue IO::WaitReadable, EOFError; end
    p got.size == n + 3, got.include?("END")
    trap("USR1", "DEFAULT")
  end
end

# a_fifo
Dir.mktmpdir do |dir|
  Dir.chdir(dir) do
    File.mkfifo("ff")
    n = Dir.children("/proc/self/fd").size
    $w = nil
    $in = false
    trap("USR1") { ($in = false; $w = File.open("ff", File::WRONLY | File::NONBLOCK) rescue nil; sleep 0.05; raise "stop") if $in }
    pid = spawn("i=0; while [ ! -e over ] && [ $i -lt 400 ]; do sleep 0.05; kill -USR1 #{$$} 2> /dev/null || exit 0; i=$((i+1)); done")
    5.times do
      begin
        $in = true
        File.open("ff", "r") { p :opened }
      rescue => e
        p e.message
      end
      $w&.close
    end
    File.write("over", "")
    Process.wait pid
    p Dir.children("/proc/self/fd").size - n
    trap("USR1", "DEFAULT")
  end
end

# a_dup_orphan
Dir.mktmpdir do |dir|
  Dir.chdir(dir) do
    STDOUT.fileno; IO.pipe
    def m(io) = (io.dup; nil)
    io = IO.popen("exit 3", "r+")
    m(io)
    200.times { "x" * 1000 }
    GC.start; GC.start
    sleep 0.1
    system("true")
    io.close
    p $?.exitstatus
  end
end

# h_reopen_ahead
Dir.mktmpdir do |dir|
  Dir.chdir(dir) do
    File.write("in", (1..6).map { |i| "line#{i}\n" }.join)
    f = File.open("in"); g = File.open("in")
    f.gets
    g.reopen(f)
    p g.gets, f.gets, g.gets, f.gets
  end
end

# h_pipe_gc
Dir.mktmpdir do |dir|
  Dir.chdir(dir) do
    r, w = IO.pipe
    w.sync = false
    begin; loop { w.write_nonblock("x" * 4096) }; rescue IO::WaitWritable; end
    w.write "tail"
    w = nil
    GC.start
    puts "alive"
  end
end

# a_huge
Dir.mktmpdir do |dir|
  Dir.chdir(dir) do
    File.write("a", "hello")
    f = File.open("a")
    [1 << 40, 1 << 61].each do |n|
      [:readpartial, :sysread, :read_nonblock].each { |m| f.rewind; begin; p [m, f.__send__(m, n)]; rescue NoMemoryError, StandardError => e; p [m, e.class]; end }
      begin; p f.pread(n, 0); rescue NoMemoryError, StandardError => e; p [:pread, e.class]; end
    end
    n = Dir.children("/proc/self/fd").size
    20.times { IO.pipe(3.5) rescue 0 }
    p Dir.children("/proc/self/fd").size - n
  end
end
