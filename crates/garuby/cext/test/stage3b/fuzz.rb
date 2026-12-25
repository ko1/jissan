# fuzz.rb [FROM TO [short]]: random operations on sockets, by seed; one line for each step, the same under CRuby and garuby.
# short: all that is written and read is 1 to 4 bytes, so that what is read ahead is often as long as it was, and other bytes.
# (`sync = false` is left out: CRuby master drops what is not written then, docs/io.md)
require "socket"
class Rnd; def initialize(s) = @x = s * 7919 + 13; def [](n) = (@x = (@x * 1103515245 + 12345) & 0x7fffffff; (@x >> 8) % n); def of(a) = a[self[a.size]]; end
L = "127.0.0.1"
def tcp; s = TCPServer.new(L, 0); c = TCPSocket.new(L, s.addr[1]); a = s.accept; s.close; [c, a]; end
class Case
  def initialize(seed)
    @r = Rnd.new(seed); @seed = seed; @n = 0; @out = []; @k = 0
    @kind = @r.of(%i[stream stream stream tcp dgram seq])
    # (what is written to a TCP socket is there a moment later on a busy machine: TCP=1 by hand)
    @kind = :stream if @kind == :tcp && !ENV["TCP"]
  end
  def fresh
    x = case @kind when :tcp then tcp when :dgram then UNIXSocket.pair(:DGRAM) when :seq then UNIXSocket.pair(:SEQPACKET) else UNIXSocket.pair end
    ($all ||= []).concat(x); x.each { |s| s.timeout = 0.01; @r[3] }
  end
  def data = SHORT ? (@k += 1; "\n" * (@r[3] == 0 ? 1 : 0) + (0..@r[3]).map { |i| (97 + (@k * 4 + i) % 26).chr }.join) : long
  def long = (@k += 1; ("%s%d" % [(97 + @k % 26).chr * (1 + @r[5]), @k % 10]) + (@r[2] == 0 ? "\n" : "") + (@r[3] == 0 ? "tail" + (65 + @k % 26).chr : ""))
  def step(l)
    $stderr.puts "#{@seed}.#{@n + 1} #{l}"  + " #{(@s.map { |x| x.closed? ? nil : [x.timeout, x.fcntl(3) & 2048] } rescue 0)}" if ENV["V"]
    v = begin; yield; rescue IOError, SystemCallError, ArgumentError, TypeError, RuntimeError => e; [e.class, e.message.gsub(/fd:\d+/, "fd:N").sub(/ @ rsock_\w+/, "")]; end
    v = v.class if IO === v
    v = v.size if String === v && v.size > 300
    @out << "#{@seed}.#{@n += 1} #{l}: #{v.inspect.gsub(/fd \d+/, "fd N").gsub(/:\d{4,5}\b|, \d{4,5}\b/, ":P")}"
  end
  # (what a line that did not come to its end leaves: CRuby drops it, garuby has it)
  def drain(s) = (loop { x = s.read_nonblock(9999, exception: false); break if x.nil? || x == :wait_readable })
  def line(s)
    s.gets
  rescue IO::TimeoutError, SystemCallError
    drain(s) rescue 0
    raise
  end
  def one(depth)
    s = @r.of(@s); n = SHORT ? @r[4] : @r[7]
    case SHORT && @r[3] > 0 ? [37, 37, 37, 16, 36, 9, 0, 6, 10, 21][@r[10]] : @r[36]
    when 0, 1, 2 then d = data; step("write") { s.write(d) }
    when 3 then d = data; step("send") { s.send(d, 0) }
    when 4 then d = data; step("sendmsg") { s.sendmsg(d) }
    when 5 then d = data; step("write_nb") { s.write_nonblock(d, exception: false) }
    when 6, 7, 8 then step("gets") { line(s) }
    when 9, 10 then step("read_nb #{n}") { s.read_nonblock(n, exception: false) }
    when 11 then step("recv #{n}") { s.recv(n + 1) }
    when 12 then step("recv_nb #{n}") { s.recv_nonblock(n + 1, exception: false) }
    when 13 then step("recvmsg") { s.recvmsg_nonblock(n + 1, exception: false).then { |m| Array === m ? m[0] : m } }
    when 14 then step("getc") { s.getc }
    when 15 then step("ungetbyte") { s.ungetbyte("U" * (n + 1)) }
    when 16, 17 then step("opt") { s.getsockopt(:SOCKET, :TYPE).int }
    when 18 then step("nread") { s.read_nonblock(n + 2, exception: false) }
    when 19 then step("sync=") { @r[2]; 0 }
    when 20 then step("flush") { s.flush }
    when 21 then step("dnrl") { s.do_not_reverse_lookup = @r[2] == 0; s.do_not_reverse_lookup }
    when 22 then step("state") { [s.closed?, s.sync, s.binmode?, s.autoclose?, s.class, s.inspect] }
    when 23 then step("close_read") { s.close_read } if @r[3] == 0 && @kind != :dgram
    when 24 then step("close_write") { s.close_write } if @r[3] == 0 && @kind != :dgram
    when 25 then step("close") { s.close } if @r[4] == 0
    when 26 then step("dup") { @keep << s; @s[@s.index(s)] = s.dup.tap { |d| d.timeout = 0.01; $all << d }; 1 }
    when 27 then x, y = fresh; @keep << y; (step("reopen") { s.reopen(x) } unless s.closed?); step("reopen write") { y.write("R\nreo") }
    when 28 then GC.start; 20.times { "g" * 500 }
    when 29 then step("select") { IO.select(@s.reject(&:closed?), nil, nil, 0)&.map(&:size) }
    when 30 then step("addr") { [s.local_address.afamily, s.recvfrom_nonblock(n + 1, exception: false)] } if Socket === s
    when 31 then nest(depth) { }
    when 32 then step("raise") { nest(depth) { raise "out" } }
    when 33 then step("throw") { catch(:x) { nest(depth) { throw :x, 7 } } }
    when 34 then fiber(depth)
    when 35 then step("eof") { s.eof? }
    when 36 then step("partial") { IO.select([s], nil, nil, 0) ? s.readpartial(4) : 0 }     # (CRuby's readpartial does not heed the timeout)
    when 37 then o = @s[@s.index(s) ^ 1]; d = "\n" + data; step("refill") { o.write(d); IO.select([s], nil, nil, 0) && line(s) }
    end
  end
  # a frame of the extension around: the copies of its call are the outer ones
  def nest(depth)
    return if depth > 3
    UNIXSocket.pair do |a, b|
      a.timeout = b.timeout = 0.01; ($all ||= []).push(a, b)
      had = @s
      @s = had + [a, b]
      (1 + @r[8]).times { one(depth + 1) }
      yield
    ensure
      @s = had
    end
  end
  def fiber(depth)
    return if depth > 3
    ($all ||= []) << f = Fiber.new { nest(depth) { Fiber.yield; 2.times { one(depth + 1) } } }
    f.resume
    3.times { one(depth + 1) }
    f.resume if @r[2] == 0
  end
  def run
    $all = []
    @keep = []
    body = -> { (30 + @r[40]).times { one(0) } }
    # (in the block of a function of the extension, its copies live as long as the block)
    if (SHORT || @r[2] == 0) && @kind == :stream then UNIXSocket.pair { |a, b| @s = [a, b]; @s.each { |x| x.timeout = 0.01 }; body.() } else @s = fresh; body.() end
  rescue RuntimeError, SystemCallError, IOError => e
    @out << "#{@seed} left: #{e.class}"
  ensure
    puts @out
    $stdout.flush
  end
end
RUNS = ARGV[0] ? [[ARGV[0].to_i, ARGV[1].to_i, ARGV[2] == "short"]] : [[1, 15, false], [31, 60, true]]
RUNS.each do |from, to, short|
  Object.send(:remove_const, :SHORT) if defined?(SHORT)
  SHORT = short
  (from..to).each { |i| Case.new(i).run }
end
puts "done"
