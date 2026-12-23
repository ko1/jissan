begin; raise "x"; rescue; at_exit { a = []; 10.times { a << "z" * 10 }; GC.start }; nil.foo; end
