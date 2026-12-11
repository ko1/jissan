class A
  def initialize_dup(o); puts "idup"; super; end
  def initialize_clone(o, freeze: nil); puts "iclone #{freeze.inspect}"; super; end
  def initialize_copy(o); puts "icopy"; super; end
end
A.new.dup
A.new.clone
A.new.clone(freeze: false)
class B; def initialize_copy(o); puts "B copy"; end; end
B.new.dup
B.new.clone
puts Object.new.to_s.match?(/\A#<Object:0x\h{16}>\z/)
o = Object.new
puts o.to_s == o.to_s
puts o.inspect == o.to_s
o.instance_variable_set(:@a, 1)
puts o.inspect.sub(/0x\h{16}/, "XX")
