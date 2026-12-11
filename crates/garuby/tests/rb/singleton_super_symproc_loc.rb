# `class Q < singleton` is a TypeError (it panicked); source_location of a Symbol#to_proc method / proc is nil.
o = Object.new
begin
  class Q < o.singleton_class; end
rescue TypeError => e
  p e.message
end
p defined?(Q)
c = Class.new { define_method(:klass, :class.to_proc) }
p c.instance_method(:klass).source_location
p c.new.method(:klass).source_location
p :to_s.to_proc.source_location
