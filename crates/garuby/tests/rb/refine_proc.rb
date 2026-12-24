# Proc#refined
module S; refine(String) { def shout = upcase }; end
l = ->(s) { s.shout }.refined(S)
begin; Class.new { define_method(:m, l) }; rescue ArgumentError => e; p e.message; end
begin; :upcase.to_proc.refined(S); rescue ArgumentError => e; p e.message; end
begin; -> {}.refined(42); rescue TypeError => e; p e.message; end
begin; "a".method(:upcase).to_proc.refined(S); rescue ArgumentError => e; p e.message; end
p Proc.instance_method(:refined).arity
p proc { "a".shout }.refined(S).binding.eval('"b".shout') rescue p $!.class
p proc { eval('"b".shout') }.refined(S).call
module SO; refine(String) { def shout = upcase + "!" }; end
module IO2; refine(Integer) { def doubled = self * 2 }; end
def t
  -> {
    inner = ->(s, n) { [s.shout, n.doubled] }
    inner.refined(SO).call("hi", 3)
  }.refined(IO2).call
end
p((t rescue $!))
r = proc { using SO }.refined(IO2)
p((r.call rescue $!.message)); p((Module.new.module_eval(&proc { using SO }.refined(IO2)) rescue $!.message))
p((proc { -> { using SO }.call }.refined(IO2).call rescue $!.message))
