# def / alias / undef in the instance_eval of an object that can have no singleton class: TypeError.
def t(n) = (r = begin; yield; rescue Exception => e; [e.class, e.message]; end; puts "#{n}: #{r.inspect}".gsub(/0x\h+/, "XX"))
module MM; end
OBJ = [0, 2**70, 1.5, 1e300, :sym, :"a#{1}b", nil, true, false, "lit".dup, 1r, 1i, Object.new.freeze, [1].freeze, (1..2)]
OBJ.each_with_index do |o, i|
  t("#{i} def") { o.instance_eval { def zz1 = :z }; [o.zz1, o.singleton_methods, (1.zz1 rescue :no)] }
  t("#{i} exec") { o.instance_exec(1) { |x| def zz2 = :z }; [o.zz2] }
  t("#{i} alias") { o.instance_eval { alias zz3 to_s }; o.respond_to?(:zz3) }
  t("#{i} undef") { o.instance_eval { undef zz1 }; 1 }
  t("#{i} str") { o.instance_eval("def zz4 = 1"); [o.zz4] }
  t("#{i} dsm") { o.define_singleton_method(:zz5) { 1 }; [o.zz5] }
  t("#{i} defs") { def o.zz6 = 1; [o.zz6] }
  t("#{i} ext") { o.extend(MM); o.singleton_class.include?(MM) }
  t("#{i} ext0") { o.extend }
  t("#{i} scinc") { o.singleton_class.include(MM); 1 }
  t("#{i} sclass") { class << o; def zz7 = 1; end; o.zz7 }
  t("#{i} const") { o.instance_eval { QQ = 1 }; r = Object.const_defined?(:QQ); Object.send(:remove_const, :QQ) if r; r }
  t("#{i} dm") { o.instance_eval { self.class.send(:define_method, :zz8) { 8 } }; o.zz8 }
  t("#{i} nested") { o.instance_eval { [1].each { def zz9 = 9 } }; o.zz9 }
  t("#{i} class") { o.instance_eval { class Zz10; def a = 5; end; Zz10.new.a } }
  t("#{i} vis") { o.instance_eval { [Module.nesting, self.equal?(o)] } }
end
t(:inner) { "x".instance_eval { 0.instance_eval { def zza = 1 } } }
t(:inner2) { 0.instance_eval { Object.new.instance_eval { def zza = 1; zza } } }
t(:inner3) { 0.instance_eval { String.class_eval { def zzb = 1 }; "".zzb } }
t(:meth) { 0.instance_eval { define_singleton_method(:x) { } } }
