# eval reached another way (send, alias, method): the caller's locals in registers are not
# seen (garuby: NotImplementedError naming the variable, docs/eval.md 2.4); code that does not
# touch them runs.  `reg` is true when the value is CRuby's or the error is that one.

def reg
  yield
rescue NotImplementedError => e
  e.message.include?("kept in a register")
end

def m1
  x = 1
  [send(:eval, "1 + 2"), send(:eval, "y = 5; y * 2"), reg { send(:eval, "x") == 1 }]
end
p m1

def m2
  x = 1
  [1].each { x += 1 }
  # `x` is in the environment (the block uses it): seen
  [send(:eval, "x"), send(:eval, "x = 7"), x]
end
p m2

module Kernel
  alias my_eval eval
end

def m3
  q = 3
  [my_eval("[1, 2].map { |v| v * 3 }"), reg { my_eval("q") == 3 }, reg { my_eval("q = 4"); q == 4 }]
end
p m3

def m4
  z = 2
  [method(:eval).call("40 + 2"), reg { method(:eval).call("z * 2") == 4 }]
end
p m4

def m5
  w = 1
  begin
    send(:eval, "w")
  rescue NotImplementedError
  end
  # the rescued error leaves the program running and the variable as it was
  [w, send(:eval, "self.class")]
end
p m5

# NotImplementedError is raised before the code runs: no side effect
$side = 0
def m6
  v = 1
  reg { send(:eval, "$side += 1; v") }
  $side
end
p m6 <= 1
