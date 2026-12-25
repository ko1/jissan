# Names, addresses, options, control messages: no connection.
require_relative "common"
L = "127.0.0.1"

t(:classes) { [BasicSocket, Socket, IPSocket, TCPSocket, TCPServer, UDPSocket, UNIXSocket, UNIXServer, Addrinfo, SocketError, Socket::ResolutionError, Socket::Option, Socket::AncillaryData, Socket::UDPSource, Socket::Ifaddr].map { |c| [c, c.superclass] } }
t(:constants) { l = (Socket.constants - IO.constants).sort; [l.size, l.first(40), Socket::Constants.constants.size] }
t(:values) { Socket::Constants.constants.sort.map { |c| Socket::Constants.const_get(c) }.hash == Socket::Constants.constants.sort.map { |c| Socket.const_get(c) }.hash }
t(:sum) { Socket::Constants.constants.sort.map { |c| v = Socket::Constants.const_get(c); v.is_a?(Integer) ? v : v.sum }.sum }
t(:methods) { [BasicSocket, Socket, IPSocket, TCPSocket, TCPServer, UDPSocket, UNIXSocket, UNIXServer, Addrinfo, Socket::Option, Socket::AncillaryData].map { |c| [c.instance_methods(false).sort, c.singleton_methods(false).sort] } }
t(:no_init) { BasicSocket.new }
t(:no_args) { TCPSocket.new }
t(:socket_args) { [ex { Socket.new }, ex { Socket.new(:NOPE) }, ex { Socket.new(:INET, :NOPE) }, ex { Socket.new(:INET, :STREAM, 77777) }, ex { Socket.new("AF_NOPE", 1) }, ex { Socket.new(nil, 1) }, ex { Socket.new(99, 1) }] }
t(:allocate) { s = TCPSocket.allocate; [ex { s.read }, ex { s.addr }, ex { s.close }, ex { s.recv(1) }, ex { s.closed? }, ex { s.setsockopt(1, 2, 3) }, s.inspect.class] }

# sockaddr
t(:pack4) { s = Socket.sockaddr_in(80, L); [s, s.encoding, Socket.unpack_sockaddr_in(s), Socket.pack_sockaddr_in(80, L) == s] }
t(:pack6) { s = Socket.sockaddr_in(8080, "::1"); [s, Socket.unpack_sockaddr_in(s)] }
t(:pack_any) { [Socket.sockaddr_in(0, ""), Socket.sockaddr_in(0, "0.0.0.0"), Socket.sockaddr_in("http", L), Socket.sockaddr_in(nil, L)].map { |s| Socket.unpack_sockaddr_in(s) } }
t(:pack_nil) { Socket.unpack_sockaddr_in(Socket.sockaddr_in(5, nil))[0] }
t(:pack_un) { s = Socket.sockaddr_un("/tmp/x"); [s.bytesize, s.bytes.first(12), Socket.unpack_sockaddr_un(s)] }
t(:pack_un_abstract) { s = Socket.sockaddr_un("\0abc"); [s.bytesize, Socket.unpack_sockaddr_un(s)] }
t(:pack_un_long) { [ex { Socket.sockaddr_un("a" * 109) }, Socket.unpack_sockaddr_un(Socket.sockaddr_un("a" * 108)).size] }
t(:unpack_bad) { [ex { Socket.unpack_sockaddr_in("") }, ex { Socket.unpack_sockaddr_in("abc") }, ex { Socket.unpack_sockaddr_in(Socket.sockaddr_un("/x")) }, ex { Socket.unpack_sockaddr_un(Socket.sockaddr_in(1, L)) }, ex { Socket.unpack_sockaddr_in(1) }] }
t(:pack_bad) { [ex { Socket.sockaddr_in(1, 2) }, ex { Socket.sockaddr_in(Object.new, L) }, ex { Socket.sockaddr_un(1) }, ex { Socket.sockaddr_in("no-such-service", L) }, ex { Socket.sockaddr_in(1, "a" * 2000) }] }

# Addrinfo
A4 = Addrinfo.tcp(L, 80)
A6 = Addrinfo.tcp("::1", 443)
AU = Addrinfo.unix("/tmp/sock")
t(:ai) { [A4, A6, AU, Addrinfo.udp(L, 53), Addrinfo.ip(L), Addrinfo.unix("/a", :DGRAM), Addrinfo.unix("\0q")] }
t(:ai_parts) { [A4, A6, AU].map { |a| [a.afamily, a.pfamily, a.socktype, a.protocol, a.canonname, a.ipv4?, a.ipv6?, a.unix?, a.ip?, a.to_sockaddr, a.to_s == a.to_sockaddr] } }
t(:ai_ip) { [A4.ip_address, A4.ip_port, A4.ip_unpack, A6.ip_unpack, AU.unix_path, ex { AU.ip_address }, ex { A4.unix_path }] }
t(:ai_inspect) { [A4.inspect, A4.inspect_sockaddr, A6.inspect_sockaddr, AU.inspect_sockaddr, Addrinfo.new(["AF_INET", 80, "name", L]).inspect] }
t(:ai_new) { [Addrinfo.new(Socket.sockaddr_in(1, L)), Addrinfo.new(Socket.sockaddr_in(1, L), :INET, :STREAM), Addrinfo.new(["AF_INET6", 1, "x", "::1"], nil, :DGRAM), Addrinfo.new(["AF_UNIX", "/x"]), Addrinfo.new(Socket.sockaddr_in(1, L), Socket::PF_INET, Socket::SOCK_STREAM, Socket::IPPROTO_TCP)] }
t(:ai_bad) { [ex { Addrinfo.new }, ex { Addrinfo.new(1) }, ex { Addrinfo.new(["AF_NOPE", 1, 2, 3]) }, ex { Addrinfo.new(["AF_INET", 1, "a", "a..b"]) }, ex { Addrinfo.new("x", :NOPE) }, ex { Addrinfo.tcp(L, "no-such") }] }
%w[10.0.0.1 172.16.0.1 172.32.0.1 192.168.1.1 127.9.9.9 224.0.0.1 8.8.8.8].each { |a| t("v4 #{a}") { i = Addrinfo.ip(a); [i.ipv4_private?, i.ipv4_loopback?, i.ipv4_multicast?] } }
%w[:: ::1 ff02::1 fe80::1 fec0::1 fd00::1 ::ffff:1.2.3.4 ::1.2.3.4 ff01::1 ff05::2 ff08::3 ff0e::4 2001:db8::1].each do |a|
  t("v6 #{a}") { i = Addrinfo.ip(a); [i.ip_address, *%i[ipv6_unspecified? ipv6_loopback? ipv6_multicast? ipv6_linklocal? ipv6_sitelocal? ipv6_unique_local? ipv6_v4mapped? ipv6_v4compat? ipv6_mc_nodelocal? ipv6_mc_linklocal? ipv6_mc_sitelocal? ipv6_mc_orglocal? ipv6_mc_global? ipv6_to_ipv4].map { |m| i.send(m) }] }
end
t(:ai_marshal) { [A4, A6, AU].map { |a| b = Marshal.load(Marshal.dump(a)); [b.inspect == a.inspect, b.to_sockaddr == a.to_sockaddr] } }
t(:ai_dup) { [A4.dup.inspect, A4.clone.to_sockaddr == A4.to_sockaddr, A4 == A4.dup] }
t(:ai_get) { Addrinfo.getaddrinfo(L, 80, nil, :STREAM).map(&:inspect) }
t(:ai_get_num) { Addrinfo.getaddrinfo("::1", 80, :INET6, :DGRAM, nil, Socket::AI_NUMERICHOST).map(&:inspect) }
t(:ai_get_timeout) { Addrinfo.getaddrinfo(L, 80, nil, :STREAM, timeout: 5).map(&:inspect) }
t(:ai_foreach) { a = []; Addrinfo.foreach(L, 80, nil, :STREAM) { |x| a << x.ip_port }; a }
t(:ai_get_bad) { [ex { Addrinfo.getaddrinfo("1.2.3", 80, :INET6, :STREAM, nil, Socket::AI_NUMERICHOST) }, ex { Addrinfo.getaddrinfo("a..b", 80) }.first] }
t(:resolution_error) { begin; Addrinfo.getaddrinfo("x y", nil, nil, nil, nil, Socket::AI_NUMERICHOST); rescue Socket::ResolutionError => e; [e.class, e.message, e.error_code == Socket::EAI_NONAME, e.is_a?(SocketError)]; end }
t(:ai_name) { [A4.getnameinfo(Socket::NI_NUMERICHOST | Socket::NI_NUMERICSERV), A6.getnameinfo(Socket::NI_NUMERICHOST | Socket::NI_NUMERICSERV), A4.getnameinfo[1]] }
t(:ai_family) { a = A4.family_addrinfo("0.0.0.0", 3); [a, ex { A4.family_addrinfo("::1", 3) }, ex { A4.family_addrinfo(AU) }] }

# the old functions
t(:getaddrinfo) { Socket.getaddrinfo(L, 80, nil, :STREAM) }
t(:getaddrinfo6) { Socket.getaddrinfo("::1", "http", Socket::AF_INET6, Socket::SOCK_STREAM, nil, nil, false) }
t(:getnameinfo) { [Socket.getnameinfo(["AF_INET", 80, L], Socket::NI_NUMERICHOST | Socket::NI_NUMERICSERV), Socket.getnameinfo(Socket.sockaddr_in(80, L), Socket::NI_NUMERICHOST), Socket.getnameinfo(["AF_INET", 80, nil, L], Socket::NI_NUMERICHOST | Socket::NI_NUMERICSERV)] }
t(:getnameinfo_bad) { [ex { Socket.getnameinfo(["AF_INET", 80]) }, ex { Socket.getnameinfo(["AF_UNIX", 80, "x"]) }, ex { Socket.getnameinfo(1) }] }
t(:service) { [Socket.getservbyname("http"), Socket.getservbyname("domain", "udp"), Socket.getservbyport(80), Socket.getservbyport(53, "udp"), ex { Socket.getservbyname("nope-x") }, ex { Socket.getservbyport(1, "x") }] }
t(:hostname) { [Socket.gethostname == `hostname`.chomp, Socket.gethostname.encoding] }
t(:getaddress) { [IPSocket.getaddress(L), IPSocket.getaddress("::1"), IPSocket.getaddress("localhost").size > 2, ex { IPSocket.getaddress("a..b") }.first] }
t(:localhost) { Addrinfo.getaddrinfo("localhost", 80, :INET, :STREAM).map(&:ip_address) }
t(:ip_list) { [Socket.ip_address_list.map(&:ip_address).include?(L), Socket.ip_address_list.all?(Addrinfo)] }
t(:ifaddrs) { l = Socket.getifaddrs; lo = l.select { |i| i.name == "lo" && i.addr&.ipv4? }.first; [l.first.class, lo.ifindex, lo.addr, lo.netmask, lo.dstaddr.class, lo.broadaddr, lo.flags & Socket::IFF_LOOPBACK, lo.inspect] }

# options
t(:opt) { o = Socket::Option.int(:INET, :SOCKET, :KEEPALIVE, 1); [o, o.family, o.level, o.optname, o.data, o.int, o.to_s == o.data] }
t(:opt_kinds) { [Socket::Option.bool(:INET, :SOCKET, :KEEPALIVE, true).bool, Socket::Option.linger(true, 10), Socket::Option.linger(true, 10).linger, Socket::Option.byte(:INET, :SOCKET, :KEEPALIVE, 7).byte, Socket::Option.ipv4_multicast_ttl(3), Socket::Option.ipv4_multicast_loop(1).ipv4_multicast_loop] }
t(:opt_inspect) { [Socket::Option.new(:INET, :TCP, :NODELAY, [1].pack("i")), Socket::Option.new(:INET, :SOCKET, :RCVTIMEO, [1, 500_000].pack("l!l!")), Socket::Option.new(:INET6, :IPV6, :V6ONLY, [1].pack("i")), Socket::Option.new(:INET, 99, 98, "ab"), Socket::Option.new(:UNIX, :SOCKET, :PASSCRED, "abc"), Socket::Option.new(:INET, :SOCKET, :ERROR, [111].pack("i"))] }
t(:opt_unpack) { [Socket::Option.linger(nil, 10).unpack("ii"), ex { Socket::Option.new(:INET, :SOCKET, :LINGER, "x").linger }, ex { Socket::Option.new(:INET, :SOCKET, :KEEPALIVE, "x").int }, ex { Socket::Option.new(:INET, :NOPE, 1, "x") }, ex { Socket::Option.new(1) }] }

# control messages
t(:anc) { a = Socket::AncillaryData.new(:INET, :TCP, :NODELAY, "x"); [a, a.family, a.level, a.type, a.data, a.cmsg_is?(:TCP, :NODELAY), a.cmsg_is?(:SOCKET, :RIGHTS)] }
t(:anc_int) { a = Socket::AncillaryData.int(:UNIX, :SOCKET, :RIGHTS, 1); [a.int, a.level, a.type, a.unix_rights] }
t(:anc_rights) { a = Socket::AncillaryData.unix_rights(STDERR); [a.unix_rights.size, a.unix_rights[0] == STDERR, a.data.unpack("i"), ex { Socket::AncillaryData.unix_rights(1) }] }
t(:anc_pktinfo) { a = Socket::AncillaryData.ip_pktinfo(Addrinfo.ip(L), 1, Addrinfo.ip("127.0.0.2")); [a, a.ip_pktinfo] }
t(:anc_pktinfo6) { a = Socket::AncillaryData.ipv6_pktinfo(Addrinfo.ip("::1"), 1); [a, a.ipv6_pktinfo, a.ipv6_pktinfo_addr, a.ipv6_pktinfo_ifindex] }
t(:anc_bad) { [ex { Socket::AncillaryData.new(:INET, :NOPE, 1, "") }, ex { Socket::AncillaryData.new(:INET, :TCP, 1, "xx").int }, ex { Socket::AncillaryData.new(:INET, :TCP, 1, "").ip_pktinfo }] }

GC.start
puts "done"
