# raise with an object: `exception` is what it calls (the message given: a copy)
def base(e) = e.backtrace.map { |l| File.basename(l) }
def t
  yield
rescue Exception => e
  p [e.class, e.message, e.cause&.message, e.backtrace&.map { |l| l[/:(\d+):/, 1].to_i }]
end
t { begin; raise "a"; rescue => e; raise e, "n"; end }
t { e = RuntimeError.new("a"); raise e, "n" }
t { begin; raise "a"; rescue => e; f = (raise e, "n" rescue $!); p f.equal?(e), e.message, f.message; raise f; end }
t { begin; raise "c"; rescue; begin; raise "a"; rescue => e; raise e, "n"; end; end }
t { begin; raise "a"; rescue => e; raise e, "n", cause: nil; end }
t { begin; raise "a"; rescue => e; raise e, e; end }
class E1 < StandardError; def exception(*a) = a.empty? ? self : E1.new("mine #{a}"); end
t { raise E1.new("x"), "y" }
t { raise E1, "y" }
class E2 < StandardError; def self.exception(*a) = new("cls #{a}"); end
t { raise E2 }
t { raise E2, "y" }
t { raise E2, "y", ["b:1"] }
class O; def exception(m = "dflt") = ArgumentError.new(m); end
t { raise O.new }
t { raise O.new, "m" }
class O2; def exception(*) = 5; end
t { raise O2.new }
t { raise O2.new, "m" }
t { raise 5 }
t { raise 5, "m" }
t { raise Object, "m" }
t { raise Object }
t { raise String }
t { raise nil }
class E3 < StandardError; def initialize(a, b = 2) = super("#{a}#{b}"); end
t { raise E3, 1 }
t { raise E3.new(1), "z" }
class E4 < StandardError; def message = "over"; attr_accessor :x; end
t { e = E4.new("a"); e.x = 3; begin; raise e, "b"; rescue => f; p f.x, f.equal?(e); raise; end }
z = RuntimeError.new("fz").freeze
begin
  raise "a"
rescue => e
  begin
    raise e, "n"
  rescue => f
    p base(f), base(e), f.backtrace_locations&.map(&:lineno)
  end
  g = e.exception("q")
  p base(g), g.backtrace_locations&.map(&:lineno), g.cause
  begin
    raise g
  rescue => h
    p base(h)
  end
  e.set_backtrace(["x:1"])
  begin
    raise e, "n2"
  rescue => f
    p base(f)
  end
  begin
    raise e, "n3", ["y:2"]
  rescue => f
    p base(f)
  end
end
