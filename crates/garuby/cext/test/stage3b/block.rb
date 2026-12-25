# Descriptors that block (they came from elsewhere), signals while something waits, what is given to children, leaks.
require_relative "common"
L = "127.0.0.1"
NONBLOCK = 2048
def flags(io) = io.fcntl(3)
def blocking(io) = (io.fcntl(4, flags(io) & ~NONBLOCK); io)
def blocks?(io) = flags(io) & NONBLOCK == 0
# a signal to this process after `t` seconds, while the block runs
def later(t = 0.2, sig = :USR1)
  pid = spawn("sleep #{t}; kill -#{sig} #{Process.pid}")
  yield
ensure
  Process.wait(pid)
end
def raising
  trap(:USR1) { raise "handler" }
  yield
ensure
  trap(:USR1, "DEFAULT")
end

t(:new_ones) { pair { |c, a| server { |s, n| u = UNIXSocket.pair; d = UDPSocket.new; k = Socket.new(:INET, :STREAM); [c, a, s, *u, d, k].map { |x| blocks?(x) } } } }
t(:recv) { pair { |c, a| blocking(a); c.write("abc"); r = [a.recv(2), a.recvfrom(5)[0], blocks?(a)]; c.close; r << a.recv(1) } }
t(:recv_signal) { pair { |c, a| blocking(a); [raising { later { ex { a.recv(1) } } }, blocks?(a), c.write("x"), a.recv(1)] } }
t(:recv_child) { pair { |c, a| blocking(a); pid = spawn("sleep 0.2; printf late >&#{c.fileno}", c => c); r = [a.recv(9), blocks?(a)]; Process.wait(pid); r } }
t(:recvmsg_signal) { pair { |c, a| blocking(a); [raising { later { ex { a.recvmsg } } }, blocks?(a)] } }
t(:recvmsg_child) { pair { |c, a| blocking(a); pid = spawn("sleep 0.2; printf late >&#{c.fileno}", c => c); r = [a.recvmsg[0], blocks?(a)]; Process.wait(pid); r } }
t(:accept_signal) { server { |s, n| blocking(s); [raising { later { ex { s.accept } } }, blocks?(s)] } }
t(:accept_child) { server { |s, n| blocking(s); kid = child("require 'socket'; sleep 0.2; TCPSocket.open('127.0.0.1', #{n}) { |c| c.write 'hi' }"); a = s.accept; r = [a.read, blocks?(s), blocks?(a)]; kid.close; r } }
t(:accept_count) { server { |s, n| blocking(s); hit = 0; trap(:USR1) { hit += 1 }; kid = child("require 'socket'; sleep 0.6; TCPSocket.new('127.0.0.1', #{n}).close"); later(0.1) { later(0.3) { s.accept } }; kid.close; trap(:USR1, "DEFAULT"); hit } }
t(:send) { pair { |c, a| blocking(c); x = "s" * 3_000_000; pid = spawn("sleep 0.2; wc -c", in: a, out: "#{DIR}/n"); a.close; r = [c.send(x, 0), blocks?(c)]; c.close; Process.wait(pid); r << File.read("#{DIR}/n").to_i } }
t(:send_signal) { pair { |c, a| blocking(c); x = "s" * 30_000_000; r = raising { later { ex { c.send(x, 0) } } }; [r, blocks?(c)] } }
t(:read_write) { pair { |c, a| blocking(c); blocking(a); c.write("line\nmore"); r = [a.gets, a.readpartial(10), a.read_nonblock(1, exception: false)]; r + [c.write_nonblock("z"), a.recv_nonblock(5), blocks?(a)] } }
t(:udp) { a = UDPSocket.new; a.bind(L, 0); blocking(a); b = UDPSocket.new; b.connect(L, a.addr[1]); blocking(b); [b.send("u", 0), a.recvfrom(5)[0], raising { later { ex { a.recvfrom(5) } } }, b.send("v", 0, L, a.addr[1]), a.recvmsg[0], blocks?(a), blocks?(b)] }
t(:unix_io) { UNIXSocket.pair { |a, b| blocking(b); blocking(a); r, w = IO.pipe; a.send_io(w); x = b.recv_io; w.close; x << "p"; x.close; [r.read, raising { later { ex { b.recv_io } } }, blocks?(b)] } }
t(:connect) { server { |s, n| c = blocking(Socket.new(:INET, :STREAM)); [c.connect(Socket.sockaddr_in(n, L)), blocks?(c), s.accept.class] } }
t(:for_fd) { UNIXSocket.pair { |a, b| s = blocking(Socket.for_fd(b.fileno)); s.autoclose = false; a.write "q"; [s.recv(1), blocks?(b)] } }

t(:handlers) { pair { |c, a| hit = 0; trap(:USR1) { hit += 1; c.write("from the handler") if hit == 1 }; r = later { a.recv(100) }; trap(:USR1, "DEFAULT"); [r, hit] } }
t(:close_in_handler) { pair { |c, a| trap(:USR1) { a.close }; r = later { ex { a.recv(100) } }; trap(:USR1, "DEFAULT"); [r[0] <= StandardError, a.closed?] } }
t(:select_signal) { pair { |c, a| hit = 0; trap(:USR1) { hit += 1 }; r = later { IO.select([a], nil, nil, 0.5) }; trap(:USR1, "DEFAULT"); [r, hit] } }
t(:connect_signal) { s = Socket.new(:INET, :STREAM); s.bind(Addrinfo.tcp(L, 0)); s.listen(0); n = port(s.local_address.ip_port); l = []; r = raising { later(0.5) { ex { 5.times { l << TCPSocket.new(L, n) } } } }; l.each(&:close); s.close; r }
t(:timeout_long) { pair { |c, a| hit = 0; trap(:USR1) { hit += 1 }; a.timeout = 0.4; t0 = Process.clock_gettime(Process::CLOCK_MONOTONIC); r = later(0.1) { ex { a.gets } }; d = Process.clock_gettime(Process::CLOCK_MONOTONIC) - t0; trap(:USR1, "DEFAULT"); [r, hit, d > 0.35] } }

# one Thread in a call on a descriptor that blocks does not stop the others
t(:thread_recv) { pair { |c, a| blocking(a); th = Thread.new { a.recv(9) }; sleep 0.1; c.write("later"); [th.value, blocks?(a)] } }
t(:thread_recvmsg) { pair { |c, a| blocking(a); th = Thread.new { a.recvmsg[0] }; sleep 0.1; c.write("later"); [th.value, blocks?(a)] } }
t(:thread_accept) { server { |s, n| blocking(s); th = Thread.new { s.accept }; sleep 0.1; c = TCPSocket.new(L, n); c.close; [th.value.read, blocks?(s)] } }
t(:thread_send) { pair { |c, a| blocking(c); x = "s" * 5_000_000; th = Thread.new { c.send(x, 0) }; sleep 0.1; k = 0; k += a.readpartial(1 << 20).bytesize while k < x.bytesize; [th.value, blocks?(c)] } }
t(:thread_close) { pair { |c, a| th = Thread.new { ex { a.recv(9) } }; sleep 0.1; a.close; [th.value, a.closed?] } }

# a child gets no descriptor that is not given to it, and none of its own is O_NONBLOCK by accident
t(:cloexec) { pair { |c, a| `ls /proc/self/fd`.split.map(&:to_i).select { |x| [c.fileno, a.fileno].include?(x) } } }
t(:echo) { UNIXSocket.pair { |a, b| kid = spawn("while read l; do echo \"<$l>\"; done", in: b, out: b); b.close; r = 3.times.map { |i| a.puts(i); a.gets }; a.close_write; r << a.read; Process.wait(kid); r } }

# leaks: descriptors and memory
def fds = Dir.children("/proc/self/fd").size
def rss = File.read("/proc/self/status")[/VmRSS:\s+(\d+)/, 1].to_i
t(:fd_left) { GC.start; n = fds; 300.times { pair { |c, a| c.write("x"); a.read_nonblock(1) rescue 0 } }; 100.times { TCPSocket.new(L, 1) rescue 0 }; GC.start; fds - n <= 2 }
t(:rss) do
  work = ->(k) { UNIXSocket.pair { |a, b| k.times { |i| a.send("m" * 5000, 0); b.recv(9000); a.write("line\n"); b.gets; a.sendmsg("q"); b.recvmsg; b.recv_nonblock(1, exception: false); a.setsockopt(:SOCKET, :KEEPALIVE, 1); a.local_address; Socket.sockaddr_in(i % 1000, L) } } }
  work.(ENV["FEW"] ? 20 : 3000)
  GC.start
  m = rss
  work.(ENV["FEW"] ? 20 : 12_000)
  GC.start
  rss - m < 100_000
end
puts "done"
