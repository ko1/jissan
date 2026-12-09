D = Class.new
begin; D.new.foo; rescue NoMethodError => e; puts e.message; end
