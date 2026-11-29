class Foo
  private def priv; end
  protected def prot; end
end
obj = "hello"
begin; obj.no_such; rescue NoMethodError => e; p e.name, e.receiver.equal?(obj), e.class; end
begin; Foo.new.priv; rescue NoMethodError => e; p e.name, e.receiver.class, e.message; end
begin; Foo.new.prot; rescue NoMethodError => e; p e.name; end
begin; nil.zork(1); rescue NoMethodError => e; p e.name, e.receiver; end
begin; zork_var; rescue NameError => e; p e.name, e.receiver.inspect, e.class; end
begin; Bar; rescue NameError => e; p e.name, e.receiver, e.message; end
begin; Foo::Baz; rescue NameError => e; p e.name, e.receiver, e.message; end
begin; Foo.const_get(:Qux); rescue NameError => e; p e.name, e.receiver; end
begin; Foo.const_get(:"a-b"); rescue NameError => e; p e.name, e.receiver, e.message; end
begin; Foo.const_set(:lower, 1); rescue NameError => e; p e.name, e.message; end
e = NameError.new("msg", :nm)
p e.name, e.message
begin; e.receiver; rescue ArgumentError => x; p x.message; end
p NameError.new.name
GC.start
begin; [1].zork; rescue NoMethodError => e; GC.start; p e.receiver, e.name; end
