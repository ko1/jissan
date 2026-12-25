# The descriptors 1 and 2 are files here (run.sh): the mode of the open file is changed and put back.
def t(label)
  $stdout.puts "#{label}: #{yield.inspect}"
rescue Exception => e
  $stdout.puts "#{label}: raised #{e.class}: #{e.message.lines.first&.chomp}"
end
require "io/nonblock"
E = $stderr
t(:at_first) { E.nonblock? }
t(:set) { a = E.nonblock?; E.nonblock = true; b = E.nonblock?; E.nonblock = true; c = E.nonblock?; E.nonblock = false; [a, b, c, E.nonblock?] }
t(:set_ret) { [E.send(:nonblock=, nil).equal?(E), E.send(:nonblock=, 1).equal?(E), E.nonblock?, E.send(:nonblock=, false).equal?(E)] }
t(:block) { E.nonblock { |io| [io.equal?(E), E.nonblock?] } + [E.nonblock?] }
t(:block_false) { E.nonblock(false) { E.nonblock? } }
t(:block_nil) { E.nonblock(nil) { E.nonblock? } }
t(:block_true) { E.nonblock(true) { E.nonblock(false) { E.nonblock? } } }
t(:nested) { E.nonblock { a = E.nonblock?; b = E.nonblock(false) { E.nonblock? }; [a, b, E.nonblock?] } + [E.nonblock?] }
t(:raise) { E.nonblock { raise KeyError, "in" } }
t(:after_raise) { E.nonblock? }
t(:break) { E.nonblock { break :b } }
t(:after_break) { E.nonblock? }
t(:throw) { catch(:x) { E.nonblock { throw :x, 3 } } }
t(:after_throw) { E.nonblock? }
t(:no_block) { E.nonblock }
t(:after_no_block) { E.nonblock = false; E.nonblock? }
t(:argc) { E.nonblock(1, 2) { } }
t(:argc0) { E.nonblock?(1) }
t(:arity) { %i[nonblock? nonblock= nonblock].map { |m| IO.instance_method(m).arity } }
t(:many) { 2000.times { E.nonblock { } }; E.nonblock? }
puts "done"
