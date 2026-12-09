def t; yield; rescue Exception => e; puts "ERR #{e.class}: #{e.message}"; end
t { p "az".succ, "zz".succ, "a9".succ, "Zz".succ, "-9".succ, "1.9.9".succ, "".succ, "a-".succ, "***".succ, "<<koala>>".succ }
t { p ("a".."e").to_a, ("a"..."e").to_a, ("az".."bc").to_a, ("08".."11").to_a, ("c".."a").to_a }
t { p ("a".."e").max(2), ("a".."e").min(2), ("a".."e").map(&:upcase), ("a".."e").include?("c"), ("a".."e").first(2) }
t { p ("a".."e").each_slice(2).to_a, ("a".."c").count, ("a".."c").sum("") }
t { p "a1b22".scan(/\d+/), "a1b22".scan(/([a-z])(\d+)/), "abab".scan("ab"), "abc".scan(//), "xyz".scan(/q/) }
t { r = []; "a1b22".scan(/\d/) { |m| r << [m, $~[0]] }; p r }
t { f = proc{|x|x+1}; g = proc{|x|x*2}; p (f >> g).call(3), (f << g).call(3), (f >> g).lambda?, (method(:Integer) >> g).call("4") }
t { p proc{|x,y|x+y}.curry[1][2], ->(a,b,c){a+b+c}.curry[1,2][3], ->(a,b){a+b}.curry.arity, ->(*a){a}.curry(3)[1][2][3] }
t { p ->(a,b){}.curry(3) }
t { p proc{|x|x} >> 3 }
t { p [1].all?(Integer) }
p 1.frozen?, :a.frozen?, nil.frozen?, 1.5.frozen?, (1..2).frozen?, Object.new.frozen?
