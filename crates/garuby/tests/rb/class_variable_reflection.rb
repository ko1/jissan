class A; @@a = 1; end; module M; @@m = 2; end; class B < A; include M; @@b = 3; end
p B.class_variables, B.class_variables(false), M.class_variables, A.class_variables(false)
[:x, "@x", "@@", "@@1", "@@a b", :"@@ok", 1, nil].each { |n|
  begin; p A.class_variable_get(n); rescue Exception => e; p [e.class, e.message]; end
  begin; p A.class_variable_defined?(n); rescue Exception => e; p [e.class, e.message]; end
  begin; p A.class_variable_set(n, 1); rescue Exception => e; p [e.class, e.message]; end
}
p A.class_variable_set(:@@q, 5), A.class_variable_get(:@@q)
begin; A.class_variable_get(:@@zz); rescue NameError => e; p e.message, e.name, e.receiver; end
p B.remove_class_variable(:@@b)
begin; B.remove_class_variable(:@@b); rescue NameError => e; p e.message; end
begin; B.remove_class_variable(:@@a); rescue NameError => e; p e.message; end
p A.class_variable_defined?(:@@a), B.class_variable_defined?(:@@a), B.class_variable_get(:@@m)
p A.singleton_class.class_variables, A.singleton_class.class_variable_defined?(:@@a)
# class_variable_* on a singleton class: its own table first, then the attached class (CRuby's cvar_front_klass).
class SC; @@z = 3; end
sc = SC.singleton_class
p sc.class_variable_get(:@@z), sc.class_variables, sc.class_variable_defined?(:@@z)
sc.class_variable_set(:@@z, 9)
p SC.class_variable_get(:@@z), sc.class_variables(false)
sc.class_variable_set("@@x", 1)
p sc.class_variables, sc.class_variables(false), SC.class_variables, sc.class_variable_get("@@x"), SC.class_variable_defined?(:@@x)
o = Object.new
os = o.singleton_class
os.class_variable_set(:@@q, 1)
p os.class_variables, Object.class_variables.include?(:@@q)
g = Class.new { class_variable_set(:@@q, 2); def self.q = class_variable_get(:@@q) }
p g.q
class Dd; @@k = 1; end
De = Dd.dup
De.class_variable_set(:@@k, 2)
p Dd.class_variable_get(:@@k), De.class_variable_get(:@@k)
