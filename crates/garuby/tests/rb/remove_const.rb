def t; p yield; rescue Exception => e; p [e.class, e.message, (e.name rescue nil), (e.receiver rescue nil)]; end
module M; X = 1; Z = 2; end
t { M.remove_const(:X) }
t { M.send(:remove_const, :X) }
t { M.const_defined?(:X) }
t { M.constants }
M.const_set(:X, 5)
t { M.send(:remove_const, "X") }
t { M.send(:remove_const, :foo) }
t { M.send(:remove_const, 1) }
t { M.send(:remove_const) }
t { Object.send(:remove_const, :Nope) }
class C; include M; end
t { C.send(:remove_const, :Z) }
t { C::Z }
t { Module.private_instance_methods.include?(:remove_const) }
class D; A = 10; end
t { D.send(:remove_const, :A) }
t { D::A }
t { D.const_defined?(:A) }
D.const_set(:A, 11)
t { D::A }
def blk = iterator?
t { blk { } }
t { blk }
t { :abc.name }
t { :abc.name == "abc" }
