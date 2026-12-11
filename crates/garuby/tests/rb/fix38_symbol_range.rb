def t; r = yield; p r; rescue Exception => e; puts "#{e.class}: #{e.message}"; end
t { (:a..:e).to_a }
t { (:a...:e).to_a }
t { (:az..:bd).to_a }
t { (:a..:e).map { |s| s.to_s } }
t { (:x..:x).to_a }
t { r = []; (:p..:t).each { |s| r << s }; r }
t { (:A..:z).to_a.size }
t { (:a..:e).first(2) }
t { (:a..:e).count }
t { (:a..:e).include?(:c) }
t { (:a..:e).reverse_each.to_a }
t { (:a..:e).size }
t { (:a..) .class }
t { (:a..1) }
t { (1..:a) }
t { (nil..:a).class }
t { Float::MIN }
t { Float::EPSILON }
t { Float::MIN.class }
t { String.method_defined?(:upcase, false) }
t { String.method_defined?(:frozen?, false) }
t { String.method_defined?(:frozen?, true) }
t { String.method_defined?(:upcase, nil) }
t { String.method_defined? }
t { String.method_defined?(:a, true, 1) }
class Pv; private def hid = 1; def vis = 1; end
class Pv2 < Pv; end
t { [Pv.method_defined?(:hid), Pv.method_defined?(:vis, false), Pv2.method_defined?(:vis, false), Pv2.method_defined?(:vis)] }
