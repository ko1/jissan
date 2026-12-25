# Module#const_added: after a constant is set, before the body of a class, and in what order with `inherited`.
def t(n)
  r = yield
  puts "#{n}: #{r.inspect}"
rescue Exception => e
  puts "#{n}: #{e.class}: #{e.message.lines.first.to_s.strip}"
end
$l = []
class Module
  alias old_const_added const_added
  private def const_added(n) = ($l << [self, n, const_defined?(n, false)]; old_const_added(n))
end
class Sup; def self.inherited(c) = ($l << [:inherited, c, Object.const_defined?(c.name || "Zzz")]; super); end
module M1; $l << :body; X = 1; class In < Sup; $l << :in; end; end
t("order") { l = $l; $l = []; l }
class M1::In; end
module M1; class In; end; end
t("reopened") { $l }
t("const_set, A::B =, ||=, multiple") { M1.const_set(:Y, 2); M1::Z = 3; M1::W ||= 4; M1::W ||= 5; M1::P, M1::Q = 1, 2; l = $l; $l = []; l.map { |x| x[1] } }
t("Class.new, Struct.new") { M1::C = Class.new(Sup); M1::S = Struct.new(:a); Struct.new("Named", :a); l = $l; $l = []; l.map { |x| x[0, 2] } }
t("again") { v, $VERBOSE = $VERBOSE, nil; M1.const_set(:Y, 3); $VERBOSE = v; l = $l; $l = []; l }
t("autoload") { M1.autoload(:Al, "nope"); M1.autoload(:Al, "nope2"); M1.autoload(:Y, "nope"); l = $l; $l = []; l }
t("singleton") { class << M1; SC = 1; end; l = $l; $l = []; l }
t("remove, private") { M1.send(:remove_const, :Y); M1.send(:private_constant, :Z); $l }
class Module; alias const_added old_const_added; private :const_added; end
t("back") { M1::BK = 1; $l }

# a hook that raises: the constant is set, the body is not run
module Rs; def self.const_added(n) = raise("no #{n}"); end
t("raises") { module Rs; class Foo; $l << :never; end; end }
t("raises: set") { [Rs.constants, $l] }
t("raises in =") { Rs::K = 1 }
t("raises in =: set") { Rs::K }

# one that sets others, and one that looks at the class
module Se; def self.const_added(n) = (const_set("#{n}2", const_get(n)) unless n.to_s.end_with?("2")); end
t("sets others") { module Se; A = 1; class B; end; end; [Se.constants.sort, Se::B2] }
t("its value") { x = (Se::T = [1, 2]); x }
class Obj; @seen = []; class << self; attr_reader :seen; def const_added(n) = (@seen << n; super); end; end
t("in a loop") { 1000.times { |i| Obj.const_set("K#{i}", [i]) }; [Obj.seen.size, Obj::K999, Obj.seen.uniq.size] }
t("the builtin") { [Module.new.send(:const_added, :X), (Module.new.const_added(:X) rescue $!.class), (Module.new.send(:const_added) rescue $!.message)] }

# private and deprecated go with a constant that is removed
module Pr; X = 1; private_constant :X; remove_const(:X); X = 2; end
t("private_constant is gone") { Pr::X }

# parts of the core that garuby makes at their first use: the hooks do not see them
$seen = []
class Module; def const_added(n) = $seen << n; def method_added(n) = $seen << n; def append_features(b) = ($seen << self; super); private :const_added, :method_added, :append_features; end
class Class; def inherited(k) = ($seen << k; super); end
$seen.clear
t("made late") { catch(:a) { throw :a, 1 }; (throw :zz rescue $!.class); Math.sqrt(4); Mutex.new; ObjectSpace; [1, 2].cycle.first(3); Rational(1, 2); [3].lazy.map { |x| x }.to_a; $seen }
