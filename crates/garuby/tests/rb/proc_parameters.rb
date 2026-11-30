p proc{|*|}.parameters, proc{|**|}.parameters
p proc{|a, (b, c), d=1, *e, f, k:, l: 2, **m, &n|}.parameters
p lambda{|a, (b, c), d=1, *e, f, k:, l: 2, **m, &n|}.parameters
p ->(x, y = 1){}.parameters
p proc{_2}.parameters, lambda{_2}.parameters
p proc{it}.parameters, lambda{it}.parameters
p proc{|a,|}.parameters
p proc{|a| a}.parameters(lambda: true), lambda{|a|}.parameters(lambda: false)
p proc{|a; b|}.parameters
p :upcase.to_proc.parameters
p proc{}.parameters
def m(&b)= b
p m{|x|}.parameters
class X; define_method(:z){|a,b=1|}; end
p X.instance_method(:z).parameters
p proc{|_, _, (a, b), *_|}.parameters, lambda{|_, _|}.parameters
