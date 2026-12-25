# What is built on sockets: net/http, open-uri, TLS, servers.  The other side is a child process (CHILD_RUBY), as there is one Thread.
require_relative "common"
require "net/http"
require "open-uri"
require "openssl"
require "stringio"
L = "127.0.0.1"

# --- this program is the client: a server in a child, which answers `n` connections
HTTPD = <<~'RUBY'
  require "socket"
  s = TCPServer.new("127.0.0.1", 0)
  $stdout.sync = true
  puts s.addr[1]
  loop do
    c = s.accept
    while (l = c.gets)
      m, path, = l.split
      h = {}
      while (x = c.gets) && x != "\r\n"
        k, v = x.chomp.split(": ", 2)
        h[k.downcase] = v
      end
      body = h["content-length"] ? c.read(h["content-length"].to_i) : nil
      if h["transfer-encoding"] == "chunked"
        body = +""
        while (n = c.gets.to_i(16)) > 0
          body << c.read(n); c.gets
        end
        c.gets
      end
      keep = h["connection"] != "close"
      case path
      when "/chunked" then c.write "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhello\r\n6\r\n world\r\n0\r\n\r\n"
      when "/big" then b = "0123456789" * 50_000; c.write "HTTP/1.1 200 OK\r\nContent-Length: #{b.size}\r\n\r\n", b
      when "/close" then c.write "HTTP/1.0 200 OK\r\n\r\nuntil the end"; keep = false
      when "/redirect" then c.write "HTTP/1.1 302 Found\r\nLocation: /ok\r\nContent-Length: 0\r\n\r\n"
      when "/404" then c.write "HTTP/1.1 404 Not Found\r\nContent-Length: 4\r\n\r\ngone"
      when "/slow" then sleep 1; c.write "HTTP/1.1 200 OK\r\nContent-Length: 1\r\n\r\ns"
      when "/cut" then c.write "HTTP/1.1 200 OK\r\nContent-Length: 100\r\n\r\nshort"; keep = false
      when "/gzip" then require "zlib"; b = Zlib.gzip("zipped " * 100); c.write "HTTP/1.1 200 OK\r\nContent-Encoding: gzip\r\nContent-Length: #{b.bytesize}\r\n\r\n", b
      when "/quit" then c.write "HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n"; c.close; exit
      else b = "#{m} #{path} #{h["host"].sub(/\d+$/, "P")} #{h["x-a"].inspect} #{body.inspect}"; c.write "HTTP/1.1 200 OK\r\nContent-Type: text/plain; charset=utf-8\r\nX-B: b\r\nContent-Length: #{b.bytesize}\r\n\r\n#{b unless m == "HEAD"}"
      end
      break unless keep
    end
    c.close
  end
RUBY

httpd = child(HTTPD)
HP = port(httpd.gets.to_i)
U = "http://#{L}:#{HP}"
begin
  t(:get) { [Net::HTTP.get(URI("#{U}/ok")), Net::HTTP.get(L, "/ok", HP)] }
  t(:response) { r = Net::HTTP.get_response(URI("#{U}/ok?a=b")); [r.class, r.code, r.message, r["x-b"], r.content_type, r.type_params, r.body, r.http_version] }
  t(:start) { Net::HTTP.start(L, HP) { |h| [h.get("/1").body, h.get("/2", { "X-A" => "v" }).body, h.post("/3", "data").body, h.head("/4").body, h.request(Net::HTTP::Put.new("/5"), "put").body, h.started?] } }
  %w[chunked big close 404 gzip redirect].each { |x| t("get #{x}") { r = Net::HTTP.get_response(URI("#{U}/#{x}")); [r.code, r.body, r["location"]] } }
  t(:stream) { a = []; Net::HTTP.start(L, HP) { |h| h.request_get("/big") { |r| r.read_body { |c| a << c.bytesize } } }; [a.sum, a.size > 1] }
  t(:body_stream) { Net::HTTP.start(L, HP) { |h| q = Net::HTTP::Post.new("/s"); q.body_stream = StringIO.new("streamed"); q["Transfer-Encoding"] = "chunked"; h.request(q).body } }
  t(:body_stream_len) { Net::HTTP.start(L, HP) { |h| q = Net::HTTP::Post.new("/s"); q.body_stream = StringIO.new("s" * 40_000); q.content_length = 40_000; h.request(q).body } }
  t(:post_form) { Net::HTTP.post_form(URI("#{U}/f"), "a" => "1 2", "b" => "é").body }
  t(:read_timeout) { h = Net::HTTP.new(L, HP); h.read_timeout = 0.1; h.max_retries = 0; e = ex { h.start { h.get("/slow") } }; sleep 1; e.first }
  t(:cut) { ex { Net::HTTP.get(URI("#{U}/cut")) } }
  t(:open_uri) { URI.open("#{U}/ok") { |f| [f.class, f.read, f.status, f.content_type, f.charset, f.base_uri] } }
  t(:open_uri_redirect) { URI.open("#{U}/redirect") { |f| [f.base_uri.path, f.read] } }
  t(:open_uri_big) { URI.open("#{U}/big") { |f| [f.class, f.size] } }
  t(:open_uri_404) { ex { URI.open("#{U}/404") } }
  t(:keep) { h = Net::HTTP.start(L, HP); r = 200.times.map { |i| h.get("/#{i}").body.size }.sum; h.finish; r }
ensure
  Net::HTTP.get(URI("#{U}/quit"))
  httpd.close
end
t(:refused) { ex { Net::HTTP.get(URI("#{U}/ok")) } }

# --- this program is the server: rack's interface over sockets, IO.select over many clients
APP = lambda do |env|
  b = env["rack.input"].read
  [200, { "content-type" => "text/plain", "x-method" => env["REQUEST_METHOD"] }, ["#{env["PATH_INFO"]}?#{env["QUERY_STRING"]} ", b]]
end
def respond(c, buf)
  head, rest = buf.split("\r\n\r\n", 2)
  line, *hs = head.split("\r\n")
  m, uri, = line.split
  path, q = uri.split("?", 2)
  n = hs.grep(/\Acontent-length: /i).first.to_s[/\d+/].to_i
  rest << c.readpartial(n - rest.bytesize) while rest.bytesize < n
  st, h, body = APP.call("REQUEST_METHOD" => m, "PATH_INFO" => path, "QUERY_STRING" => q.to_s, "rack.input" => StringIO.new(rest), "rack.errors" => $stderr)
  b = body.to_enum.to_a.join
  c.write "HTTP/1.1 #{st} OK\r\n", h.map { |k, v| "#{k}: #{v}\r\n" }.join, "content-length: #{b.bytesize}\r\nconnection: close\r\n\r\n", b
end
CLIENT = <<~'RUBY'
  require "net/http"
  n, k = ARGV.map(&:to_i)
  r = k.times.map { |i| Thread.new { x = Net::HTTP.post(URI("http://127.0.0.1:#{n}/p#{i}?q=#{i}"), "b" * i * 1000); [x.code, x["x-method"], x.body.size, x.body[0, 9]] } }.map(&:value)
  p r.sort
RUBY
t(:select_server) do
  server do |s, n|
    kid = child(CLIENT, n, 8)
    bufs = {}
    done = 0
    while done < 8
      rs, = IO.select([s, *bufs.keys], nil, nil, 20)
      break puts("select_server: timeout") if rs.nil?
      rs.each do |io|
        if io.equal?(s)
          c = s.accept_nonblock(exception: false)
          bufs[c] = +"" unless c == :wait_readable
        else
          x = io.read_nonblock(16384, exception: false)
          next if x == :wait_readable
          bufs[io] << x if x
          next if x && !bufs[io].include?("\r\n\r\n")
          respond(io, bufs.delete(io))
          io.close
          done += 1
        end
      end
    end
    r = kid.read
    kid.close
    r
  end
end
t(:fiber_server) do
  server do |s, n|
    kid = child(CLIENT, n, 4)
    fibers = 4.times.map do
      c = s.accept
      Fiber.new do
        buf = +""
        until buf.include?("\r\n\r\n")
          x = c.read_nonblock(100, exception: false)
          x == :wait_readable ? Fiber.yield(c) : buf << x
        end
        respond(c, buf)
        c.close
        nil
      end
    end
    fibers.select(&:alive?).each(&:resume) until fibers.none?(&:alive?)
    r = kid.read
    kid.close
    r
  end
end

# --- TLS, a certificate of its own
KEY = OpenSSL::PKey::RSA.new(2048)
CERT = OpenSSL::X509::Certificate.new.tap do |c|
  c.version = 2; c.serial = 1; c.subject = c.issuer = OpenSSL::X509::Name.parse("/CN=localhost")
  c.public_key = KEY.public_key; c.not_before = Time.now - 60; c.not_after = Time.now + 3600
  f = OpenSSL::X509::ExtensionFactory.new(c, c)
  c.add_extension(f.create_extension("subjectAltName", "DNS:localhost,IP:127.0.0.1"))
  c.add_extension(f.create_extension("basicConstraints", "CA:TRUE", true))
  c.sign(KEY, "SHA256")
end
File.write("#{DIR}/key", KEY.to_pem)
File.write("#{DIR}/cert", CERT.to_pem)
TLSD = <<~'RUBY'
  require "openssl"; require "socket"
  dir = ARGV[0]
  s = TCPServer.new("127.0.0.1", 0)
  ctx = OpenSSL::SSL::SSLContext.new
  ctx.cert = OpenSSL::X509::Certificate.new(File.read("#{dir}/cert")); ctx.key = OpenSSL::PKey.read(File.read("#{dir}/key"))
  $stdout.sync = true
  puts s.addr[1]
  ss = OpenSSL::SSL::SSLServer.new(s, ctx)
  ARGV[1].to_i.times do
    c = ss.accept
    while (l = c.gets)
      break if l == "\r\n"
      path ||= l.split[1]
      echo = l if l.start_with?("echo")
      break if echo
    end
    echo ? (c.write(echo.upcase); c.write("x" * 100_000)) : c.write("HTTP/1.1 200 OK\r\nContent-Length: 6\r\nConnection: close\r\n\r\nsecret")
    c.close
  rescue OpenSSL::SSL::SSLError, SystemCallError
  end
RUBY
tlsd = child(TLSD, DIR, 5)
TP = port(tlsd.gets.to_i)
def ctx(verify = true) = OpenSSL::SSL::SSLContext.new.tap { |c| c.verify_mode = verify ? OpenSSL::SSL::VERIFY_PEER : OpenSSL::SSL::VERIFY_NONE; c.cert_store = OpenSSL::X509::Store.new.tap { |s| s.add_cert(CERT) } }
t(:tls) { s = OpenSSL::SSL::SSLSocket.new(TCPSocket.new(L, TP), ctx); s.hostname = "localhost"; s.sync_close = true; s.connect; s.post_connection_check("localhost"); s.puts "echo me"; r = [s.gets, s.read.size, s.peer_cert.subject.to_s, s.cipher.size, s.ssl_version, s.to_io.class, s.close, s.io.closed?]; r }
t(:tls_nonblock) { s = OpenSSL::SSL::SSLSocket.new(TCPSocket.new(L, TP), ctx(false)); begin; s.connect_nonblock; rescue IO::WaitReadable; IO.select([s]); retry; rescue IO::WaitWritable; IO.select(nil, [s]); retry; end; s.write_nonblock("echo nb\n"); b = +""; loop { x = s.read_nonblock(50_000, exception: false); x == :wait_readable ? IO.select([s]) : x ? b << x : break }; s.close; [b[0, 9], b.size] }
t(:https) { h = Net::HTTP.new(L, TP); h.use_ssl = true; h.cert_store = ctx.cert_store; r = h.get("/s"); [r.code, r.body] }
t(:https_unverified) { h = Net::HTTP.new(L, TP); h.use_ssl = true; ex { h.get("/s") }.first }
t(:tls_plain) { c = TCPSocket.new(L, TP); c.write("not tls\r\n\r\n"); r = c.read; c.close; r.class } rescue p($!)
tlsd.close
TLSC = <<~'RUBY'
  require "openssl"; require "socket"
  c = OpenSSL::SSL::SSLSocket.new(TCPSocket.new("127.0.0.1", ARGV[0].to_i))
  c.connect; c.puts "from the child"; print c.gets; c.close
RUBY
t(:tls_server) { server { |s, n| kid = child(TLSC, n); x = OpenSSL::SSL::SSLContext.new; x.cert = CERT; x.key = KEY; a = OpenSSL::SSL::SSLServer.new(s, x).accept; l = a.gets; a.puts(l.upcase); a.close; r = [l, kid.read]; kid.close; r } }

# --- a pair shared with a child process, a descriptor handed to one
t(:pair_child) { a, b = UNIXSocket.pair; pid = spawn("cat; echo end", in: b, out: b); b.close; a.write("through cat\n"); a.close_write; r = a.read; Process.wait(pid); [r, $?.success?] }
t(:child_server) { server { |s, n| pid = spawn(*RUBY_CMD, "-rsocket", "-e", "s = TCPServer.for_fd(#{s.fileno}); c = s.accept; c.write('by the child'); c.close", s => s); c = TCPSocket.new(L, n); r = c.read; Process.wait(pid); r } }
t(:signal) { server { |s, n| hit = 0; old = trap(:USR1) { hit += 1 }; pid = spawn("sleep 0.3; kill -USR1 #{Process.pid}; sleep 0.3; kill -USR2 #{Process.pid}"); trap(:USR2) { raise "from the handler" }; r = [ex { s.accept }, hit]; Process.wait(pid); trap(:USR1, "DEFAULT"); r << s.closed? } }
t(:signal_recv) { pair { |c, a| pid = spawn("sleep 0.3; kill -USR2 #{Process.pid}"); r = [ex { a.recv(1) }, begin; c.write("z"); a.recv(1); end]; Process.wait(pid); r } }
t(:signal_close) { server { |s, n| trap(:USR1) { s.close }; pid = spawn("sleep 0.3; kill -USR1 #{Process.pid}"); r = ex { s.accept }.first; Process.wait(pid); trap(:USR1, "DEFAULT"); r <= StandardError } }
puts "done"
