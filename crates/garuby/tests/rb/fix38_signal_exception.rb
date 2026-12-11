p Signal.list
def t; r = yield; p r; rescue Exception => e; puts "#{e.class}: #{e.message}"; end
t { SignalException.new("SIGINT").signo }
t { SignalException.new(:TERM).message }
t { SignalException.new(2, "custom").message }
t { SignalException.new(2, "custom").signo }
t { SignalException.new("INT", "x") }
t { SignalException.new }
t { SignalException.new(999) }
t { SignalException.new(0).message }
t { SignalException.new("EXIT").message }
t { SignalException.new(1.5) }
t { SignalException.new("int") }
t { SignalException.new("INT").signm }
t { Interrupt.new.signo }
t { Interrupt.new("hi").message }
t { Interrupt.ancestors.take(3) }
t { Interrupt.new("a", "b") }
t { Signal.signame(2) }
t { Signal.signame(999) }
t { Signal.signame("x") }
t { Signal.list.size }
t { SignalException.new("INT").inspect }
t { Signal.list["CLD"] }
t { SignalException.new("KILL").message }
t { RuntimeError.exception("z").message }
t { RuntimeError.exception.message }
t { e = RuntimeError.new("x"); e.exception.equal?(e) }
t { e = RuntimeError.new("x"); e.exception(e).equal?(e) }
t { e = RuntimeError.new("x"); [e.exception("y").message, e.exception("y").equal?(e), e.exception("y").class, e.message] }
t { e = RuntimeError.new("x"); e.exception(1, 2) }
t { e = RuntimeError.new("x"); e.set_backtrace(["a:1"]); e.exception("q").backtrace }
t { RuntimeError.new("x").respond_to?(:exception) }
t { class MyE < StandardError; def initialize(a, b) = super("#{a}#{b}"); end; e = MyE.new(1, 2); e.exception("z").message }
t { 1.clone(freeze: false) }
t { :a.clone(freeze: false) }
t { nil.clone(freeze: false) }
t { true.clone(freeze: false) }
t { 1.5.clone(freeze: false) }
t { 1.clone(freeze: true) }
t { 1.clone(freeze: nil) }
t { 1.clone(freeze: 1) }
t { 1.clone }
t { (2**3).dup }
