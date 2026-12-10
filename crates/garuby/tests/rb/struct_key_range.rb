S = Struct.new(:a, :b)
begin; p S.new(5 => 1); rescue => e; p e.class, e.message; end
begin; p S.new(-3 => 1); rescue => e; p e.class, e.message; end
begin; p S.new(1, 2).then { |s| s[5] = 1 }; rescue => e; p e.class, e.message; end
begin; p S.new(1, 2)[-3]; rescue => e; p e.class, e.message; end
Struct.new("Foo")
p Struct::Foo
Struct.new("Foo")
p Struct::Foo
