# The Ruby side of a C function that is a block (gcext.c `cblock_new`), loaded with the first C extension.
module GarubyCext
  # `cb`: the function and its data; `own`: the block of the C method that made it.  (`self`: whose
  # it is under `define_method` and `instance_exec`.)
  def self.make(cb, own) = proc { |*a, **kw, &b| ::GarubyCext.call(self, cb, a, kw, b, &own) }
end

# What gcext.c has a `rb_e...` for and garuby does not have yet.
[[:NoMemoryError, Exception], [:SecurityError, Exception], [:SignalException, Exception], [:Interrupt, :SignalException],
 [:ThreadError, StandardError], [:IOError, StandardError], [:EOFError, :IOError]].each do |name, sup|
  next if Object.const_defined?(name)
  Object.const_set(name, Class.new(sup.is_a?(Symbol) ? Object.const_get(sup) : sup))
end
class IO
  module WaitReadable; end unless const_defined?(:WaitReadable)
  module WaitWritable; end unless const_defined?(:WaitWritable)
  class TimeoutError < ::IOError; end unless const_defined?(:TimeoutError)
end
