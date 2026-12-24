# What `trap`, `Signal` and `Process.kill` return and raise.
def t
  r = yield
  p r
rescue Exception => e
  puts "#{e.class}: #{e.message}"
end
pr = proc { |n| $got = n }
t { trap(:USR1, pr) }
t { trap("SIGUSR1", "IGNORE").equal?(pr) }
t { trap("USR1", nil) }
t { trap(10, "SIG_DFL") }
t { trap("USR1", "EXIT") }
t { trap("USR1", "SYSTEM_DEFAULT") }
t { trap("USR1", "DEFAULT") }
t { trap("USR1", "") }
t { trap("USR1", "SIG_IGN") }
t { trap("USR1", "DEFAULT") }
t { trap("EXIT") { } }
t { trap("EXIT", "DEFAULT").class }
t { trap(0, nil) }
t { trap(0, "DEFAULT") }
t { trap("CHLD", "DEFAULT") }
t { trap("WINCH", "DEFAULT") }
t { trap("WINCH", "IGNORE") }
t { trap("WINCH", "DEFAULT") }
t { trap("NOPE") { } }
t { trap("SIGNOPE") { } }
t { trap(:nope) { } }
t { trap(65) { } }
t { trap(-1) { } }
t { trap(1000) { } }
t { trap(nil) { } }
t { trap(1.5) { } }
t { trap([]) { } }
t { trap("USR1") }
t { trap }
t { trap("USR1", "DEFAULT", 3) }
%w[SEGV BUS ILL FPE VTALRM].each { |s| t { trap(s) { } } }
t { trap("KILL") { } }
t { trap("STOP") { } }
t { Signal.list["INT"] }
t { Signal.list.class }
t { Signal.list.sort }
t { Signal.signame(2) }
t { Signal.signame(0) }
t { Signal.signame(15) }
t { Signal.signame(99) }
t { Signal.signame("x") }
t { Process.kill(0, $$) }
t { Process.kill(:EXIT, $$) }
t { Process.kill(:NOPE, $$) }
t { Process.kill("SIGUSR9", $$) }
t { Process.kill(:USR1) }
t { Process.kill(1000, $$) }
t { trap(:USR1) { |*a| $got = a }; [Process.kill(:USR1, $$, $$), $got] }
t { Process.kill(:USR1, $$); $got }
t { trap(:USR1, "$got = :string"); Process.kill(:USR1, $$); $got }
t { trap(:USR1, "EXIT"); Process.kill(:USR1, $$) }
t { trap(:USR1, "DEFAULT"); Process.kill(:USR1, $$) }
t { trap(:INT, "DEFAULT"); Process.kill(:INT, $$) }
t { Process.kill("HUP", $$) }
t { Process.kill(15, $$) }
t { trap(:TERM, "IGNORE"); Process.kill(15, $$) }
t { Interrupt.new.message }
t { Interrupt.new.signo }
t { SignalException.new("INT").signo }
t { trap(:USR1) { exit 3 }; begin; Process.kill(:USR1, $$); rescue SystemExit => e; [e.status, e.message]; end }
t { [trap(:CHLD, "IGNORE"), trap(:CHLD, "IGNORE"), trap(:CHLD, "DEFAULT"), trap(:CHLD, "SYSTEM_DEFAULT"), trap(:CHLD, "DEFAULT")] }
t { [trap(:PIPE) { }, trap(:PIPE, "DEFAULT").class, trap(:PIPE, "IGNORE"), trap(:PIPE, "SYSTEM_DEFAULT"), trap(:PIPE, "DEFAULT"), trap(:PIPE, "DEFAULT")] }
