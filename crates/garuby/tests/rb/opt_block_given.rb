# block_given? is Kernel's private method: opt_block_given does it itself only while that is what
# self finds; defined?(yield) is not a method call.
def m = block_given?
def m_in_block = [1].map { block_given? }
def m_send = send(:block_given?)
def m_defined = defined?(yield)
p m, m {}, m_in_block, m_in_block {}, m_send, m_send {}, m_defined, m_defined {}

begin
  Object.new.block_given?
rescue NoMethodError => e
  p e.message
end

class Foo
  def block_given? = :foo_given
  def m = block_given?
  def d = defined?(yield)
end
p Foo.new.m, Foo.new.m {}, Foo.new.d {}, m {}

module Kernel
  alias orig_block_given? block_given?
  def block_given? = :kernel_given
end
p m, m {}, m_defined {}
module Kernel
  alias block_given? orig_block_given?
end
p m, m {}
def kq = Kernel.block_given?
p kq, kq {}
