# What the programs of stage3b/ share.  Ports, descriptors and pids are not the same twice: `P` learns them.
$stdout.sync = true
Warning[:experimental] = false
require "socket"
require "timeout"
PORTS = []
def port(n) = (PORTS << n unless PORTS.include?(n); n)
def hide(s)
  s = s.dup
  PORTS.sort_by { |x| -x }.each { |x| s = s.gsub(/(?<!\d)#{x}(?!\d)/, "PORT") }
  s.gsub(/fd[: ]?\d+/, "fd N").gsub(Process.pid.to_s, "PID").gsub(/0x[0-9a-f]{8,}/, "0xX")
end
def t(label)
  r = Timeout.respond_to?(:timeout) ? yield : nil
  r = [r.bytesize, r.sum, r.encoding] if r.is_a?(String) && r.bytesize > 300
  puts "#{label}: #{hide(r.inspect)}"
rescue Exception => e
  puts "#{label}: raised #{e.class}: #{hide(e.message.lines.first.to_s.chomp)}"
end
# the exception of the block
def ex
  yield
  :none
rescue Exception => e
  [e.class, hide(e.message)]
end
# a server on a free port of the address
def server(host = "127.0.0.1", klass = TCPServer)
  s = klass.new(host, 0)
  port(s.addr[1])
  return s unless block_given?
  begin
    yield s, s.addr[1]
  ensure
    s.close unless s.closed?
  end
end
# two ends of a connection
def pair(host = "127.0.0.1")
  server(host) do |s, n|
    c = TCPSocket.new(host, n)
    port(c.local_address.ip_port)
    a = s.accept
    begin
      yield c, a
    ensure
      c.close
      a.close
    end
  end
end
DIR = "/tmp/garuby-sock-#{Process.pid}"
Dir.mkdir(DIR)
at_exit { Dir.children(DIR).each { |f| File.unlink("#{DIR}/#{f}") }; Dir.rmdir(DIR) }
# another process that runs this Ruby program with `args`; its IO
RUBY_CMD = (ENV["CHILD_RUBY"] || "ruby").split
def child(code, *args) = IO.popen([*RUBY_CMD, "-e", code, *args.map(&:to_s)], "r+")
