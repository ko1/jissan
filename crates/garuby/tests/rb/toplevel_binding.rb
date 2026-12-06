# `TOPLEVEL_BINDING` (docs/eval.md 8 E4): the main script names it, so its top-level locals are all
# in the environment (docs/eval.md 7 question 3 (a)), also those set after the first reference.
p defined?(TOPLEVEL_BINDING)
a = 1
t = TOPLEVEL_BINDING
p t.class, t.equal?(TOPLEVEL_BINDING), t.receiver
p t.local_variables.first(3), t.local_variable_get(:a)
def m
  TOPLEVEL_BINDING.local_variable_set(:a, 2)
  TOPLEVEL_BINDING.eval("c = a + 1")
  [TOPLEVEL_BINDING.local_variable_get(:a), TOPLEVEL_BINDING.eval("c"), TOPLEVEL_BINDING.eval("self").inspect]
end
p m, a
later = 9
p TOPLEVEL_BINDING.local_variable_get(:later), eval("later", TOPLEVEL_BINDING)
p Object::TOPLEVEL_BINDING.equal?(t), Object.const_defined?(:TOPLEVEL_BINDING)
[1].each { |i| p TOPLEVEL_BINDING.eval("a + i") rescue p $!.class }
TOPLEVEL_BINDING.eval("def from_top = :ok")
p from_top

# `return` in its eval ends the script, wherever the eval runs.
def m2
  eval("return 1", TOPLEVEL_BINDING)
  p :not_reached_in_m2
end
p :before
m2
p :not_reached
