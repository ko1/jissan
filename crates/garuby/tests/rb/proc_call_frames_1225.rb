# A Proc is called without a frame of `call`, `()`, `[]`, `yield` or `===` in the backtrace, however it is called.
pr = proc { raise "x" }
la = -> { raise "y" }
def t
  yield
rescue => e
  puts e.backtrace.map { it[/:\d+:in .*/] }, "--"
end
t { pr.call }
t { pr.() }
t { pr[] }
t { pr.yield }
t { pr === 1 }
t { la.call }
t { pr.send(:call) }
t { pr.public_send(:call) }
t { pr.method(:call).call }
t { [1].each(&pr) }
t { proc { puts caller(0).map { it[/:\d+:in .*/] }; raise "z" }.call }
class Proc; alias kall call; end
t { pr.kall }
module PP; def call(*) = super; end
Proc.prepend(PP)
t { pr.call }
t { method(:raise).to_proc.call("m") }
t { :zork.to_proc.call(1) }
