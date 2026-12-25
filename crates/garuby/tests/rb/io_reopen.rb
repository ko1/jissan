# STDOUT and the others are IOs like any: reopen, dup, close, what a child gets, and `$/`, `$_`.
require "tmpdir"
$VERBOSE = nil
Dir.mktmpdir do |dir|
  Dir.chdir(dir) do
    out = $stdout.dup
    $stdout.reopen("o", "w")
    puts "in the file"
    print "and ", "this\n"
    system("echo a child")
    `echo no`
    STDOUT.write "w\n"
    $stdout.reopen(out)
    puts "back"
    p File.read("o")
    f = File.open("p", "w")
    f.write "HEADER"
    src = File.open(File.expand_path("o"))
    src.read(3)
    p IO.copy_stream(src, f), f.pos
    f.close
    p File.read("p")
    old = $stdout
    $stdout = File.open("q", "w")
    puts 1, [2, [3]]
    p :sym
    $stdout.close
    begin
      puts "closed"
    rescue IOError => e
      STDERR.puts e.message if false
      m = e.message
    end
    $stdout = old
    p m, File.read("q")
    # (STDOUT itself cannot be used after that in CRuby)
    f = File.open("q")
    begin
      f.reopen("/no/such/dir")
    rescue SystemCallError => e
      p e.class, f.gets
    end

    File.write("a", "1\n2\n")
    $stdin.reopen("a")
    p $stdin.gets, gets, gets, $_
    $stdin.reopen("a")
    p `cat`
    $stdin.reopen("a")
    while gets
      print "+", $_
    end
    def m(f) = (f.gets; $_)
    f = File.open("a")
    f.gets
    p m(f), $_
    $/ = "2"
    f.rewind
    p f.gets, "x2".chomp
    $/ = nil
    f.rewind
    p f.gets, f.gets
    $/ = "\n"
    r, w = IO.pipe
    w.close_on_exec = false
    system("test -e /proc/self/fd/#{w.fileno} && echo there", out: w)
    w.close
    p r.read, r.close_on_exec?
    r, w = IO.pipe
    r.timeout = 0.01
    begin
      r.read
    rescue IO::TimeoutError => e
      p e.message, e.class.superclass
    end
  end
end
