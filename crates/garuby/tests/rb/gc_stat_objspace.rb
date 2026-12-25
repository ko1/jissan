# GC.stat (the keys garuby has values for) and ObjectSpace.each_object of classes and modules.
def t(label)
  r = yield
  puts "#{label}: #{r.inspect}"
rescue Exception => e
  puts "#{label}: #{e.class}: #{e.message[0, 90]}"
end
t("stat hash") { h = GC.stat; [Hash === h, h.key?(:count), h[:count].class, h.keys.all?(Symbol)] }
t("stat key") { GC.stat(:count).class }
t("stat into") { h = {x: 1}; GC.stat(h).equal?(h) && h[:x] == 1 && h.key?(:count) }
t("stat unknown") { GC.stat(:nokey_zz) }
t("stat bad") { GC.stat(1) }
t("count grows") { c = GC.count; GC.start; 2000.times { "x" * 100 }; GC.count > c }
t("stat count <= GC.count") { GC.stat(:count) <= GC.count }
class Base0; end
class Sub1 < Base0; end
class Sub2 < Sub1; end
module Mod0; end
t("each_object Class") { ObjectSpace.each_object(Class).select { |c| c <= Base0 }.sort_by(&:name) }
t("each_object singleton") { ObjectSpace.each_object(Base0.singleton_class).to_a.sort_by(&:name) }
t("each_object Module") { ObjectSpace.each_object(Module).select { |c| c.name.to_s.end_with?("Mod0") || c == Base0 }.sort_by(&:name) }
t("each_object count") { n = ObjectSpace.each_object(Class) { }; n.is_a?(Integer) && n > 100 }
t("each_object Class has core") { ObjectSpace.each_object(Class).include?(String) }
t("each_object anon") { k = Class.new(Base0); ObjectSpace.each_object(Base0.singleton_class).include?(k) }
t("garbage_collect") { ObjectSpace.garbage_collect }
