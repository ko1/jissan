p [1, 2].clone(freeze: false), {a: 1}.clone(freeze: nil), "s".clone(freeze: true)
p Object.new.clone(freeze: false).class
begin; [1].clone(freeze: 1); rescue => e; p e.class, e.message; end
begin; [1].clone(1); rescue => e; p e.class, e.message; end
class K; attr_accessor :a; end
k = K.new; k.a = 3
p k.clone.a
