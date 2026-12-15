require 'stringio'
def t; r = yield; p r; rescue Exception => e; puts "#{e.class}: #{e.message.sub(/0x\h+/, '0x')}"; end
o = Object.new
e = FrozenError.new("m", receiver: o)
t { e.receiver.equal?(o) }
t { e.message }
t { FrozenError.new("m").receiver }
t { FrozenError.new.message }
t { FrozenError.new("m", foo: 1) }
t { FrozenError.new("a", "b") }
o2 = Object.new.freeze
t { def o2.x; end }
t { o2.singleton_class.define_method(:y) { } }
t { o2.define_singleton_method(:z) { } }
o3 = Object.new
def o3.a; 1; end
o3.freeze
t { def o3.b; end }
t { o3.a }
o4 = Object.new
o4.singleton_class
o4.freeze
t { def o4.c; end }
t { Object.new.tap { |x| def x.q = 1 }.q }
t { nil.to_s.frozen? }
t { :a.to_s.frozen? }
t { true.to_s.frozen? }
t { false.to_s.frozen? }
t { 1.to_s.frozen? }
t { nil.inspect.frozen? }
t { true.inspect.frozen? }
t { "#{:a}".frozen? }
t { :a.to_s.dup.frozen? }
t { :a.to_s << "x" }
t { s = StringIO.new("abc".freeze); s.write("x") }
t { s = StringIO.new("abc".freeze); s << "x" }
t { s = StringIO.new("abc".freeze); s.puts "x" }
t { s = StringIO.new("abc".freeze); s.read }
t { s = StringIO.new("abc".freeze); s.closed_write? }
t { StringIO.new("abc".freeze, "w") }
t { StringIO.new("abc".freeze, "r").read }
t { s = StringIO.new("abc"); s.write("x"); s.string }
t { s = StringIO.new; s.string = "q".freeze; s.write("x") }
t { h = {}.compare_by_identity.freeze; h.compare_by_identity.equal?(h) }
t { h = {}.freeze; h.compare_by_identity }
t { ENV.keys.all?(&:frozen?) }
t { ENV.values.all?(&:frozen?) }
t { ENV["HOME"].frozen? }
t { ENV.fetch("HOME").frozen? }
t { ENV.to_h.keys.all?(&:frozen?) }
t { ENV.to_h.values.all?(&:frozen?) }
t { ENV.to_a.flatten.all?(&:frozen?) }
t { ENV["FROZEN_TEST_X"] = "v"; [ENV["FROZEN_TEST_X"], ENV["FROZEN_TEST_X"].frozen?] }
