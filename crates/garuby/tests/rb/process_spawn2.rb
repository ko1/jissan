# Children that cannot start, and options that are wrong after one that opens a file.
require "tmpdir"
$VERBOSE = nil

# b_errpipe2
Dir.mktmpdir do |dir|
  Dir.chdir(dir) do
    IO.pipe.each(&:close)
    log = File.open("log", "w")
    n = log.fileno + 2
    begin
    pid = Process.spawn("/no/such/command", n => log)
    Process.wait pid
    p $?
    rescue SystemCallError => e
      p e.class
    end
    p File.binread("log")
  end
end

# a_errpipe
Dir.mktmpdir do |dir|
  Dir.chdir(dir) do
    STDOUT.fileno; IO.pipe
    (3..9).each do |n|
      begin
        f = "o#{n}"
        pid = Process.spawn("/nonexistent/cmd", "a", n => [f, "w"])
        Process.wait pid
        puts "#{n}: no exception; status #{$?.exitstatus.inspect} termsig #{$?.termsig.inspect}; file #{(File.binread(f) rescue nil).inspect}"
      rescue SystemCallError => e
        puts "#{n}: #{e.class}; file #{(File.binread(f) rescue nil).inspect}"
      end
    end
  end
end

# a_trunc
Dir.mktmpdir do |dir|
  Dir.chdir(dir) do
    File.write("keep", "important")
    begin; system("true", out: "keep", bogus: 1); rescue => e; p e.class; end
    p File.read("keep")
    n = Dir.children("/proc/self/fd").size
    50.times { begin; system("true", out: "x", bogus: 1); rescue ArgumentError; end }
    p Dir.children("/proc/self/fd").size <= n  # (fewer: a collection closed some of before)
  end
end

# a_exec2
Dir.mktmpdir do |dir|
  Dir.chdir(dir) do
    begin
      exec("/nonexistent/cmd", "a")
    rescue SystemCallError => e
      puts e.class
    end
    r, w = IO.pipe
    r.close
    begin
      w.write "x"
    rescue SystemCallError => e
      puts "epipe #{e.class}"
    end
    puts "alive"
  end
end
