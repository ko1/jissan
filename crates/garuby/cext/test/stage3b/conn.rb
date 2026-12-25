# Connections: TCP, UNIX, UDP, Socket.  One process, so everything that must wait is ready before.
require_relative "common"
L = "127.0.0.1"

# --- TCP
t(:tcp) { pair { |c, a| c.write("hello\n"); x = a.gets; a.puts("yo"); a.close_write; [x, c.read, c.eof?] } }
t(:tcp6) { pair("::1") { |c, a| c << "x"; c.close_write; [a.read, c.addr[0], c.peeraddr[2..], a.remote_address.ipv6?] } }
t(:tcp_addr) { pair { |c, a| [c.addr, c.peeraddr, a.addr, c.addr(false), c.addr(:numeric), c.local_address, c.remote_address, c.getsockname == a.getpeername] } }
t(:tcp_inspect) { pair { |c, a| [c.inspect, a.inspect, c.close, c.inspect] } }
t(:tcp_props) { pair { |c, a| [c.class, a.class, c.sync, c.binmode?, c.external_encoding, c.fileno.class, c.tty?, c.close_on_exec?, a.close_on_exec?, c.lineno, c.pid, c.path, c.to_io.equal?(c), c.autoclose?, c.stat.socket?] } }
t(:tcp_open) { server { |s, n| r = TCPSocket.open(L, n) { |c| c.write "a"; c.close_write; 5 }; a = s.accept; [r, a.read, a.close] } }
t(:server_open) { r = nil; TCPServer.open(L, 0) { |s| r = [s.class, s.addr[0]]; port(s.addr[1]) }; r }
t(:tcp_local) { server { |s, n| c = TCPSocket.new(L, n, "127.0.0.2", 0); a = s.accept; port(c.addr[1]); r = [c.addr[3], a.peeraddr[3]]; c.close; a.close; r } }
t(:refused) { n = server { |s, n| n }; [ex { TCPSocket.new(L, n) }, ex { TCPSocket.new(L, n, connect_timeout: 1) }, ex { TCPSocket.new("::1", n) }, ex { TCPSocket.new(L, n, fast_fallback: false) }] }
t(:refused_name) { n = server { |s, n| n }; ex { TCPSocket.new("localhost", n) }.first }
t(:in_use) { server { |s, n| [ex { TCPServer.new(L, n) }] } }
t(:bad_name) { [ex { TCPSocket.new("a..b", 1) }.first, ex { TCPSocket.new(L, "no-such-service") }, ex { TCPSocket.new(L, 80, foo: 1) }] }
t(:conn_timeouts) { server { |s, n| [TCPSocket.new(L, n, connect_timeout: 5), TCPSocket.new(L, n, resolv_timeout: 5), TCPSocket.new("localhost", n, open_timeout: 5), TCPSocket.new("localhost", n, connect_timeout: 5, resolv_timeout: 5)].map { |c| c.close } } }
t(:conn_timeout_over) do
  # a full backlog: a connection that is not answered
  s = Socket.new(:INET, :STREAM); s.bind(Addrinfo.tcp(L, 0)); s.listen(0); n = port(s.local_address.ip_port)
  l = []
  r = nil
  5.times { l << TCPSocket.new(L, n, connect_timeout: 0.2) } rescue r = [$!.class, hide($!.message)]
  l.each(&:close); s.close
  r
end
t(:big) { pair { |c, a| x = "0123456789" * 300_000; got = +""; f = Fiber.new { Fiber.yield while got.bytesize < 100; 1 }; left = x; while !left.empty?; n = c.write_nonblock(left, exception: false); n == :wait_writable ? got << a.readpartial(1 << 20) : left = left.byteslice(n..); end; c.close_write; got << a.read; [got.bytesize, got == x] } }
t(:lines) { pair { |c, a| c.write("a\nb\n\nc"); c.close; [a.gets, a.lineno, a.gets(chomp: true), a.getc, a.ungetc("z"), a.read(1), a.gets(nil), a.gets, a.eof?] } }
t(:both_ways) { pair { |c, a| c.write("ab\ncd\n"); x = a.gets; a.write("reply\n"); y = a.gets; [x, y, c.gets, a.instance_variables] } }
t(:readpartial) { pair { |c, a| c.write("abc"); [a.readpartial(2), a.readpartial(100), c.close, ex { a.readpartial(1) }, a.read, a.read(1)] } }
t(:sysread) { pair { |c, a| c.syswrite("abc"); [a.sysread(2), a.sysread(9), c.close, ex { a.sysread(1) }] } }
t(:write_many) { pair { |c, a| r = c.write("a", :b, 3); c.print("x", "y"); c.printf("%03d", 7); c.putc("q"); c.close; [r, a.read] } }
t(:seek) { pair { |c, a| [ex { c.seek(0) }, ex { c.pos }, ex { c.rewind }] } }

t(:close_write) { pair { |c, a| c.write "x"; r = c.close_write; [r, a.read, ex { c.write("y") }, a.write("z"), a.close, c.read, c.closed?, c.close_read, c.closed?] } }
t(:close_read) { pair { |c, a| [c.close_read, ex { c.read }, c.write("k"), c.close_write, c.closed?, a.read, ex { c.close_read }, ex { c.close_write }] } }
t(:shutdown) { pair { |c, a| [c.shutdown(:WR), a.read, a.shutdown, c.read, ex { c.shutdown(:NOPE) }, ex { c.shutdown(9) }, c.shutdown("SHUT_RDWR")] } }
t(:closed_ops) { pair { |c, a| c.close; [c.close, c.closed?, ex { c.write("a") }, ex { c.read }, ex { c.recv(1) }, ex { c.send("a", 0) }, ex { c.addr }, ex { c.peeraddr }, ex { c.getsockname }, ex { c.setsockopt(:SOCKET, :KEEPALIVE, 1) }, ex { c.shutdown }, ex { c.recv_nonblock(1) }, ex { c.local_address }, ex { c.do_not_reverse_lookup }, ex { c.fileno }] } }
t(:epipe) { pair { |c, a| a.close; e = nil; 100.times { e = ex { c.write("x" * 1000) }; break if e != :none; IO.select([c], nil, nil, 0.05) }; e.first.name.then { |x| %w[Errno::EPIPE Errno::ECONNRESET].include?(x) } } }

t(:recv) { pair { |c, a| c.write("abcdef"); b = +"zz"; [a.recv(2), a.recv(2, 0, b), b, a.recv(100, Socket::MSG_PEEK), a.recv(100), c.close, a.recv(1), ex { a.recv(-1) }] } }
t(:recv_buffered) { pair { |c, a| c.write("ab\ncd"); a.gets; [ex { a.recv(1) }, ex { a.recv_nonblock(1) }, ex { a.sysread(1) }, a.read_nonblock(1), a.read_nonblock(10), ex { a.read_nonblock(1) }, a.read_nonblock(1, exception: false)] } }
t(:send) { pair { |c, a| [c.send("abc", 0), a.recv(9), c.send("x", Socket::MSG_OOB), ex { c.send(1, 0) }, ex { c.send("a") }] } }
t(:nonblock) { pair { |c, a| b = +"q"; [ex { a.read_nonblock(5) }, a.read_nonblock(5, exception: false), ex { a.recv_nonblock(5) }, a.recv_nonblock(5, exception: false), c.write_nonblock("hey"), IO.select([a]) == [[a], [], []], a.read_nonblock(2, b), b, a.recv_nonblock(5), c.close, IO.select([a]) && ex { a.read_nonblock(1) }, a.read_nonblock(1, exception: false), a.recv_nonblock(1)] } }
# (UNIX: a TCP socket that was full may have room a moment later, when the kernel has moved some of it)
t(:write_full) { UNIXSocket.pair { |c, a| x = "x" * 100_000; k = 0; k += 1 while c.write_nonblock(x, exception: false) != :wait_writable; [k > 0, ex { c.write_nonblock(x) }, (c.write_nonblock(x) rescue [$!.is_a?(IO::WaitWritable), $!.is_a?(Errno::EAGAIN)])] } }
t(:accept_nonblock) { server { |s, n| [ex { s.accept_nonblock }, s.accept_nonblock(exception: false), (s.accept_nonblock rescue $!.is_a?(IO::WaitReadable)), begin; c = TCPSocket.new(L, n); IO.select([s]); a = s.accept_nonblock; [a.class, a.close, c.close]; end] } }
t(:sysaccept) { server { |s, n| c = TCPSocket.new(L, n); fd = s.sysaccept; i = TCPSocket.for_fd(fd); c.write("q"); c.close; [fd.class, i.class, i.read, i.close] } }
t(:listen) { server { |s, n| [s.listen(5), ex { s.listen(nil) }, s.accept_nonblock(exception: false)] } }
t(:select) { pair { |c, a| r = [IO.select([a], nil, nil, 0), IO.select([a], [a], nil, 1) == [[], [a], []]]; c.write("1"); r << (IO.select([a, c], nil, nil, 1) == [[a], [], []]); a.gets(1) ; c.write("23"); IO.select([a]); a.getc; r << (IO.select([a], nil, nil, 0) == [[a], [], []]); r } }
t(:wait) { pair { |c, a| r = [a.wait_readable(0.01), a.wait_writable(1) == a, a.wait(0.01)]; c.write "z"; r + [a.wait_readable(1) == a, a.wait(IO::READABLE, 1), a.wait(IO::READABLE | IO::WRITABLE, 1)] } }
t(:timeout) { pair { |c, a| a.timeout = 0.05; [a.timeout, ex { a.read(1) }, ex { a.recv(1) }, ex { a.gets }] } }
t(:accept_timeout) { server { |s, n| s.timeout = 0.05; ex { s.accept } } }
t(:options) { pair { |c, a| c.setsockopt(:SOCKET, :KEEPALIVE, true); c.setsockopt(Socket::IPPROTO_TCP, Socket::TCP_NODELAY, 1); c.setsockopt(Socket::Option.linger(true, 3)); c.setsockopt(:SOCKET, :LINGER, [1, 4].pack("ii")); [c.getsockopt(:SOCKET, :KEEPALIVE).bool, c.getsockopt(:TCP, :NODELAY), c.getsockopt("SOL_SOCKET", "SO_LINGER").linger, c.getsockopt(:SOCKET, :TYPE).int, c.getsockopt(:SOCKET, :ERROR), ex { c.setsockopt(:SOCKET, :NOPE, 1) }, ex { c.getsockopt(:SOCKET, 9999) }, ex { c.setsockopt(:SOCKET, 9999, 1) }, ex { c.setsockopt(1) }, c.getsockopt(:TCP, :INFO).inspect[0, 30]] } }
t(:reverse) { pair { |c, a| r = [BasicSocket.do_not_reverse_lookup, c.do_not_reverse_lookup]; c.do_not_reverse_lookup = false; r << c.do_not_reverse_lookup << c.peeraddr[3] << a.do_not_reverse_lookup; c.do_not_reverse_lookup = true; r << c.do_not_reverse_lookup << c.dup.do_not_reverse_lookup } }
t(:reverse_flag) { BasicSocket.do_not_reverse_lookup = false; r = pair { |c, a| [c.do_not_reverse_lookup, c.close_read, c.do_not_reverse_lookup] }; BasicSocket.do_not_reverse_lookup = true; r }
t(:dup) { pair { |c, a| d = c.dup; c.close; d.write("dup"); d.close; [a.read, d.class] } }
t(:reopen) { pair { |c, a| d = TCPSocket.for_fd(c.dup.tap { |x| x.autoclose = false }.fileno); d.write("1"); d.close; c.write("2"); c.close_write; a.read } }
t(:msg) { pair { |c, a| [c.sendmsg("abc"), a.recvmsg.then { |m, ai, f, *cs| [m, ai, cs] }, c.sendmsg("defg"), a.recvmsg(2)[0], a.recvmsg_nonblock[0], ex { a.recvmsg_nonblock }, a.recvmsg_nonblock(exception: false), c.sendmsg_nonblock("z"), c.close, a.recvmsg[0], a.recvmsg] } }
t(:recvfrom) { pair { |c, a| c.write("abc"); [a.recvfrom(2), a.recvfrom(9)] } }
t(:copy_stream) { pair { |c, a| r = [IO.copy_stream(StringIO.new("s" * 100_000), c)]; r } } if (require "stringio")
t(:copy_stream2) { File.write("#{DIR}/f", "file " * 1000); pair { |c, a| n = IO.copy_stream("#{DIR}/f", c); c.close; m = IO.copy_stream(a, "#{DIR}/g"); [n, m, File.read("#{DIR}/g").sum] } }

# --- UNIX
US = "#{DIR}/s"
t(:unix) { UNIXServer.open(US) { |s| c = UNIXSocket.new(US); a = s.accept; c.write("u"); c.close_write; r = [a.read, s.path.sub(DIR, ""), c.path, c.peeraddr.map { |x| x.sub(DIR, "") }, s.addr.map { |x| x.sub(DIR, "") }, c.addr, a.class, s.inspect.sub(DIR, ""), c.inspect, a.local_address.unix_path.sub(DIR, "")]; c.close; a.close; r } }
t(:unix_errors) { [ex { UNIXSocket.new("#{DIR}/none") }.then { |c, m| [c, m.sub(DIR, "")] }, ex { UNIXServer.new(US) }.then { |c, m| [c, m.sub(DIR, "")] }, ex { UNIXSocket.new("x" * 200) }, ex { UNIXSocket.new(1) }] }
t(:unix_pair) { a, b = UNIXSocket.pair; a.write("1"); b.write("2"); r = [a.readpartial(9), b.readpartial(9), a.path, a.addr, a.peeraddr, a.class]; a.close; b.close; r }
t(:unix_pair_block) { UNIXSocket.pair { |a, b| a.puts "l"; [b.gets, b.closed?] } }
t(:unix_dgram) { a, b = UNIXSocket.pair(:DGRAM); a.send("one", 0); a.send("", 0); a.send("three", 0); [b.recv(2), b.recv(9), b.recvfrom(9)] }
t(:unix_stream_recvfrom) { UNIXSocket.pair { |a, b| a.write("x"); [b.recvfrom(4), a.recv_nonblock(1, exception: false)] } }
t(:send_io) { UNIXSocket.pair { |a, b| r, w = IO.pipe; a.send_io(w); w2 = b.recv_io; w.close; w2.write("via"); w2.close; [r.read, w2.class, a.send_io(r), b.recv_io(nil).class, a.send_io(r.fileno), (x = b.recv_io(File, "r")).class, x.close] } }
t(:send_io_bad) { UNIXSocket.pair { |a, b| [ex { a.send_io("x") }, ex { a.close; b.recv_io }] } }
t(:rights) { UNIXSocket.pair { |a, b| r, w = IO.pipe; a.sendmsg("m", 0, nil, Socket::AncillaryData.unix_rights(w)); m, _, _, c = b.recvmsg(scm_rights: true); w.close; io = c.unix_rights[0]; io.write("!"); io.close; [m, c.inspect.sub(/ \d+>/, " N>"), io.class, r.read] } }
t(:rights_drop) { UNIXSocket.pair { |a, b| r, w = IO.pipe; a.sendmsg("m", 0, nil, [:SOCKET, :RIGHTS, [w.fileno].pack("i")]); w.close; m = b.recvmsg; [m[0], m[3].unix_rights, r.read] } }
t(:creds) { UNIXSocket.pair { |a, b| b.setsockopt(:SOCKET, :PASSCRED, 1); a.write "c"; c = b.recvmsg[3]; [c.cmsg_is?(:SOCKET, :CREDENTIALS), c.data.unpack("iii") == [Process.pid, Process.uid, Process.gid], b.getpeereid == [Process.euid, Process.egid]] } }
t(:abstract) { n = "\0garuby-#{Process.pid}"; UNIXServer.open(n) { |s| c = UNIXSocket.new(n); a = s.accept; c.write "a"; c.close; [a.read, s.path.sub(/PID|\d+/, "P").inspect] } }
t(:accept_unix) { File.unlink(US); s = UNIXServer.new(US); r = [s.accept_nonblock(exception: false), ex { s.accept_nonblock }, s.listen(3)]; s.close; r }
t(:unix_name) { s = UNIXServer.for_fd(Socket.unix_server_socket("#{DIR}/n").tap { |x| x.autoclose = false }.fileno); r = [s.path.sub(DIR, ""), s.path.frozen?]; s.close; r }

# --- UDP
t(:udp) { a = UDPSocket.new; a.bind(L, 0); port(a.addr[1]); b = UDPSocket.new; b.connect(L, a.addr[1]); port(b.addr[1]); r = [b.send("hi", 0), a.recvfrom(10), a.recvfrom_nonblock(5, exception: false), ex { a.recvfrom_nonblock(5) }, b.send("to", 0, L, a.addr[1]), a.recv(1), b.send("x", 0, Socket.sockaddr_in(a.addr[1], L)), a.recvmsg.then { |m, ai,| [m, ai] }, b.inspect]; a.close; b.close; r }
t(:udp6) { a = UDPSocket.new(:INET6); a.bind("::1", 0); port(a.addr[1]); b = UDPSocket.new(Socket::AF_INET6); b.send("six", 0, "::1", a.addr[1]); port(b.addr[1]); r = [a.recvfrom(9), a.addr]; a.close; b.close; r }
t(:udp_empty) { a = UDPSocket.new; a.bind(L, 0); b = UDPSocket.new; b.connect(L, a.addr[1]); [b.send("", 0), a.recv(5), b.write("w"), a.recv(5), a.recv_nonblock(1, exception: false)] }
t(:udp_trunc) { a = UDPSocket.new; a.bind(L, 0); b = UDPSocket.new; b.connect(L, a.addr[1]); b.send("abcdef", 0); b.send("abcdef", 0); [a.recvfrom(2)[0], a.recvfrom(3, Socket::MSG_TRUNC)[0], ex { b.send("a" * 70_000, 0) }] }
t(:udp_bad) { u = UDPSocket.new; [ex { u.send("a", 0) }, ex { u.connect("a..b", 1) }.first, ex { u.bind(L, "zzz") }, ex { UDPSocket.new(:NOPE) }] }

# --- Socket
t(:socket) { s = Socket.new(:INET, :STREAM, 0); s.setsockopt(:SOCKET, :REUSEADDR, true); s.bind(Addrinfo.tcp(L, 0)); s.listen(5); port(s.local_address.ip_port); c = Socket.new(Socket::AF_INET, Socket::SOCK_STREAM); r = [c.connect(s.local_address)]; a, ai = s.accept; port(ai.ip_port); c.write("k"); c.close; r += [a.class, ai, a.read, s.inspect]; a.close; s.close; r }
t(:connect_nonblock) { server { |s, n| c = Socket.new(:INET, :STREAM); ad = Socket.sockaddr_in(n, L); r = [c.connect_nonblock(ad, exception: false)]; IO.select(nil, [c]); r << ex { c.connect_nonblock(ad) }; c2 = Socket.new(:INET, :STREAM); r << (c2.connect_nonblock(ad) rescue [$!.class, $!.message, $!.is_a?(IO::WaitWritable)]); r } }
t(:sock_refused) { n = server { |s, n| n }; c = Socket.new(:INET, :STREAM); r = [ex { c.connect(Socket.sockaddr_in(n, L)) }, ex { c.bind("x") }, ex { c.accept }, ex { c.connect(1) }]; c.close; r }
t(:sock_tcp) { server { |s, n| Socket.tcp(L, n) { |c| a = s.accept; port(c.local_address.ip_port); a.write("t"); a.close; [c.class, c.read, c.remote_address] } } }
t(:sock_tcp_opts) { server { |s, n| [Socket.tcp(L, n, connect_timeout: 3).close, Socket.tcp("localhost", n, resolv_timeout: 3, fast_fallback: true).close, Socket.tcp(L, n, L, 0).close] } }
t(:sock_tcp_refused) { n = server { |s, n| n }; [ex { Socket.tcp(L, n) }, ex { Socket.tcp("localhost", n) {} }.first] }
t(:tcp_sockets) { l = Socket.tcp_server_sockets(L, 0); port(l[0].local_address.ip_port); r = [l.size, l[0].class, l[0].local_address]; l.each(&:close); r }
t(:tcp_sockets_all) { l = Socket.tcp_server_sockets(0); port(l[0].local_address.ip_port); r = [l.map { |s| s.local_address.ip_port }.uniq.size, l.map { |s| s.local_address.ip_address }.sort]; l.each(&:close); r }
t(:loop) { n = 0; Socket.tcp_server_sockets(L, 0) { |ss| c = Socket.tcp(L, port(ss[0].local_address.ip_port)); port(c.local_address.ip_port); Socket.accept_loop(ss) { |a, ai| a.close; n = [ai.class, ai.ip_address]; break }; c.close }; n }
t(:sock_unix) { Socket.unix_server_socket("#{DIR}/su") { |s| c = Socket.unix("#{DIR}/su"); a, ai = s.accept; c.write("U"); c.close; [a.read, ai.unix?, a.close] } }
t(:sock_pair) { a, b = Socket.pair(:UNIX, :STREAM, 0); a.write("p"); a.close; [b.read, b.class, ex { Socket.pair(:INET, :STREAM) }, Socket.socketpair(:UNIX, :DGRAM).map(&:class)] }
t(:udp_loop) { r = nil; Socket.udp_server_sockets(L, 0) { |ss| n = port(ss[0].local_address.ip_port); u = Addrinfo.udp(L, n).connect; port(u.local_address.ip_port); u.write("dg"); Socket.udp_server_recv(ss) { |m, src| src.reply("re:#{m}"); r = [m, src.inspect]; break }; r << u.recv(10) }; r }
t(:ai_connect) { server { |s, n| Addrinfo.tcp(L, n).connect { |c| [c.class, c.remote_address] } } }
t(:ai_connect_opts) { server { |s, n| [Addrinfo.tcp(L, n).connect(timeout: 3).close, Addrinfo.tcp(L, n).connect_from(L, 0).close, Addrinfo.tcp(L, 0).listen.tap { |x| port(x.local_address.ip_port) }.close, Addrinfo.udp(L, 0).bind.close] } }
t(:from_to) { server { |s, n| Addrinfo.tcp(L, 0).connect_to(L, n) { |c| c.remote_address.ip_port == n } } }
t(:recvfrom_nb) { s = Socket.new(:INET, :DGRAM); s.bind(Addrinfo.udp(L, 0)); [s.recvfrom_nonblock(4, exception: false), ex { s.recvfrom_nonblock(4) }, begin; u = s.local_address.connect; port(u.local_address.ip_port); u.send("d", 0); s.recvfrom(4); end] }
t(:for_fd) { pair { |c, a| x = Socket.for_fd(c.fileno); x.autoclose = false; x.write("ff"); [x.class, a.readpartial(9), ex { TCPSocket.for_fd(999) }, ex { Socket.for_fd("x") }] } }
t(:many) { l = []; server { |s, n| 200.times { c = TCPSocket.new(L, n); a = s.accept; c.write("m"); l << a.read(1); c.close; a.close } }; l.join.size }
t(:gc_closes) { server { |s, n| 300.times { TCPSocket.new(L, n); s.accept }; GC.start; :ok } }
$stdout.flush
puts "done"
