# class_eval / module_eval / class_exec / module_exec and instance_eval / instance_exec, with a block.
K = :top
class Box
  K = :box
  def initialize = @v = 42
end
r = Box.class_eval do |c|
  def added = [:added, @v]
  attr_accessor :w
  p [self, c, K]
  :value
end
p r, Box.new.added
Box.class_exec(1, 2) { |a, b| define_method(:sum) { a + b } }
p Box.new.sum
module Mod; end
Mod.module_eval { def from_mod = :from_mod }
Mod.module_exec(:x) { |n| p [self, n] }
class UsesMod; include Mod; end
p UsesMod.new.from_mod

b = Box.new
p b.instance_eval { @v }, b.instance_eval { |o| o.equal?(b) }
p b.instance_exec(10) { |n| @v + n }
b.instance_eval do
  def only_me = :only_me
end
p b.only_me, (Box.new.only_me rescue $!.class), b.singleton_methods
p 5.instance_eval { self + 1 }, "str".instance_exec("!") { |s| self + s }

# private methods are callable without a receiver inside
class Box
  private def secret = :secret
end
p Box.new.instance_eval { secret }

# break leaves the call, next is the block's value
p Box.class_eval { break :broke }, Box.class_eval { next :nexted }

begin
  Box.class_eval
rescue ArgumentError => e
  p e.message
end
begin
  Box.class_eval(1) { }
rescue ArgumentError => e
  p e.message
end
begin
  Box.class_exec
rescue LocalJumpError => e
  p e.message
end
