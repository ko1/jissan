# Warning.warn takes any number of arguments by its arity (-1) but wants exactly one.
p Warning.method(:warn).arity
p Warning.instance_method(:warn).arity
def t
  yield
rescue Exception => e
  p e
end
t { Warning.warn }
t { Warning.warn("a", "b") }
t { Warning.warn("a", category: :zzz) }
t { Warning.warn("a", foo: 1) }
t { Warning.warn(1) }
p Warning.warn("x\n", category: :deprecated)
