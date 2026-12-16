# Nesting too deep for a Fiber's native stack is a SystemStackError, not a SEGV: the compiler
# (14_000), the AST reader (200_000) and prism's own recursion (a source over the Fiber's stack).
v = 1
run = ->(src) { Fiber.new { begin; eval(src); rescue SystemStackError => e; e.class; end }.resume }
p run.((["v"] * 14_000).join(" + "))
p run.((["v"] * 200_000).join(" + "))
p run.("v" + ".itself" * 300_000)
# shallow code still runs in a Fiber
p run.((["v"] * 100).join(" + "))
p :ok
