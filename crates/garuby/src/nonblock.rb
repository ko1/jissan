# io/nonblock (an extension of CRuby's): `require` gives it from here (require.rs EMBEDDED).
Kernel.__send__(:__load_io)

class IO
  def nonblock? = __io_fcntl(self, 3, 0) & 0o4000 != 0
  def nonblock=(on)
    f = __io_fcntl(self, 3, 0)
    __io_fcntl(self, 4, on ? f | 0o4000 : f & ~0o4000)
    self
  end
  def nonblock(on = true)
    raise LocalJumpError, "no block given" unless block_given?
    was = nonblock?
    self.nonblock = on
    yield self
  ensure
    self.nonblock = was
  end
end
