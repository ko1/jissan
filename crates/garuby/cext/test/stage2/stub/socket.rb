# What openssl.rb names of the socket library, which garuby does not have yet (docs/todo.md, bundle 4c).
class BasicSocket < IO; end
class Socket < BasicSocket
  AF_INET, AF_INET6 = 2, 10
  class ResolutionError < StandardError; end
end
class TCPSocket < BasicSocket; end
class TCPServer < TCPSocket; end
