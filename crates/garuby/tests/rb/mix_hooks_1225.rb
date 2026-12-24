# include / extend / prepend go through append_features, extend_object, prepend_features; the hooks of
# removed and undefined methods; subclasses of Module.
def t(n)
  r = yield
  puts "#{n}: #{r.inspect.gsub(/0x\h+/, "0x")}"
rescue Exception => e
  puts "#{n}: #{e.class}: #{e.message.lines.first.to_s.strip.gsub(/0x\h+/, "0x")}"
end
$l = []
def l = ($l.dup.tap { $l.clear })

# --- the way ActiveSupport::Concern does it: put off until a class
module Concern
  def self.extended(base) = base.instance_variable_set(:@deps, [])
  def append_features(base)
    if base.instance_variable_defined?(:@deps)
      base.instance_variable_get(:@deps) << self
      false
    else
      return false if base < self
      @deps.each { |d| base.include(d) }
      super
      base.extend const_get(:ClassMethods) if const_defined?(:ClassMethods)
      base.class_eval(&@blk) if instance_variable_defined?(:@blk)
    end
  end
  def included(base = nil, &b) = base ? super(base) : @blk = b
end
module Ca; extend Concern; module ClassMethods; def cm = :ca; end; included { $l << [:ca, self] }; def ia = 1; end
module Cb; extend Concern; include Ca; included { $l << [:cb, self] }; def ib = ia + 1; end
class Cc; include Cb; end
t("concern") { [Cc.cm, Cc.new.ib, Cc.ancestors.take(3), Cb.ancestors, l] }

# --- order, arguments, several at a time
module P1; %w[append_features included prepend_features prepended].each { |m| define_singleton_method(m) { |b| $l << [:p1, m, b]; super(b) } }; end
module P2; class << self; def extend_object(o) = ($l << [:p2, o.class]; super); def extended(o) = ($l << [:ext, singleton_class.include?(P2)]; nil); end; def z = :p2; end
class Q1; include P1, P2; prepend P1; end
t("order") { [Q1.ancestors.take(4), l] }
t("extend, two") { o = Object.new; [o.extend(P2, P1).equal?(o), o.z, o.singleton_class.ancestors.take(3).drop(1), l] }
module Sk; def self.append_features(b) = nil; def self.included(b) = $l << :included_still; end
class Q2; include Sk; end
t("not mixed in, included is called") { [Q2.include?(Sk), l] }
module Se; def self.extend_object(o) = nil; def se = 1; end
t("not extended") { o = Object.new; o.extend(Se); [(o.se rescue $!.class), o.singleton_methods, Se === o] }
module Rz; def self.append_features(b) = raise("no"); def self.included(b) = $l << :never; end
t("raises") { Class.new { include Rz } }
t("raises, hook") { l }
t("called directly") { m = Module.new { def q = 9 }; c = Class.new; [m.send(:append_features, c) == m, c.new.q, m.send(:extend_object, o = Object.new).equal?(o), o.q, m.send(:prepend_features, d = Class.new) == m, d.ancestors[0] == m] }
t("wrong arguments") { [(Comparable.send(:append_features, 3) rescue $!.message), (Comparable.send(:append_features) rescue $!.message), (String.send(:append_features, Object) rescue $!.class), (Object.new.extend rescue $!.message), (Object.new.extend(3) rescue $!.message), (Object.new.extend(String) rescue $!.message), (1.extend(Comparable) rescue $!.message)] }
t("frozen") { [(Class.new.freeze.include(Comparable) rescue $!.class), (Object.new.freeze.extend(Comparable) rescue $!.class), (Class.new.freeze.include(Sk) && 1)] }
t("private") { %i[append_features prepend_features extend_object included extended prepended method_added method_removed method_undefined const_added].map { |n| Module.private_method_defined?(n) }.uniq }

# --- super of the place it was mixed in at, with an append_features of its own
module H1; def self.append_features(b) = super; def go = [:h1] + super; end
module H2; def go = [:h2] + super; end
class Hb; def go = [:hb]; end
class Hc < Hb; include H1; include H2; prepend H1; def go = [:hc] + super; end
t("super") { [Hc.new.go, Hc.ancestors.take(4)] }

# --- overriding it for all modules, late
class Module
  alias __af append_features
  def append_features(b) = ($l << [:all, self, b]; __af(b))
end
module Lt; end
class Lc; include Lt; end
t("Module#append_features") { l }
class Module; alias append_features __af; private :append_features; end
class Ld; include Lt; end
t("back") { l }

# --- methods that go
class Hk
  class << self
    def method_removed(n) = $l << [:r, n]
    def method_undefined(n) = $l << [:u, n]
    def method_added(n) = $l << [:a, n]
    def singleton_method_added(n) = $l << [:sa, n]
    def singleton_method_removed(n) = $l << [:sr, n]
    def singleton_method_undefined(n) = $l << [:su, n]
    def s1 = 1
    def s2 = 2
    remove_method :s1
    undef_method :s2
  end
  def a = 1
  def b = 1
  def c = 1
  remove_method :a, :c
  undef_method :b
  def d = 1
  undef d
  undef_method :to_s
  begin; remove_method :nope; rescue NameError => e; $l << e.message; end
end
t("removed, undefined") { l }
t("of an object") { o = Object.new; def o.singleton_method_removed(n) = $l << [:osr, n]; def o.singleton_method_undefined(n) = $l << [:osu, n]; def o.x = 1; def o.y = 1; o.singleton_class.send(:remove_method, :x); o.singleton_class.send(:undef_method, :y); l }

# --- subclasses of Module
class MSub < Module
  attr_reader :tag
  def initialize(tag, k: 0, &blk)
    @tag = [tag, k]
    super(&blk)
    define_method(:ms) { [tag, k] }
  end
  def included(b) = $l << [:msub, tag, b]
  def append_features(b) = ($l << :af; super)
  def inspect = "<MSub #{tag}>"
end
M1 = MSub.new(7, k: 8) { def blk = :blk; $l << self.class; X = 1 }
class U1; include M1; end
t("Module subclass") { [M1.class, M1.tag, U1.new.ms, U1.new.blk, M1.is_a?(Module), M1.instance_of?(MSub), Module === M1, MSub === M1, MSub === Kernel, M1.name, M1.to_s, U1.ancestors.take(2), l] }
class MPlain < Module; end
t("no initialize") { m = MPlain.new { def pl = 1 }; [m, m.name, m.to_s, Class.new { include m }.new.pl, (MPlain.new(1) rescue $!.message), (MPlain.allocate rescue $!.message), (Module.allocate rescue $!.message), (Class.allocate rescue $!.message)] }
t("dup, clone") { d = M1.dup; [d.class, d.tag, Class.new { include d }.new.ms, d.name, M1.clone.class, l.size] }
t("singleton") { m = MPlain.new; def m.sg = 5; class << m; def sg2 = sg + 1; end; m.extend(Comparable); [m.sg2, m.singleton_class.superclass, m.singleton_class.include?(Comparable)] }
t("ancestors") { [MSub.ancestors.take(3), MSub.superclass, M1.singleton_class.superclass] }
class MSs < MSub; def initialize = super(1); def extra = tag; end
t("of a subclass") { m = MSs.new; [m.extra, m.class, m.module_eval { def e1 = 1; self.class }, m.instance_methods.sort] }
class MGen < Module
  def self.of(*names) = (@cache ||= {})[names] ||= new(names)
  def initialize(names) = names.each { |n| module_eval("def #{n} = :#{n}") }
  private_class_method :new
end
t("generated methods") { c = Class.new { include MGen.of(:x, :y); include MGen.of(:x, :y) }; [c.new.x, c.new.y, c.ancestors.count { |a| MGen === a }, (MGen.new([]) rescue $!.class)] }
t("many") { 1000.times.map { |i| m = MSub.new(i); Class.new { include m }.new.ms[0] }.sum + l.size }
t("errors") { [(Class.new(Class) rescue $!.message), (Module.new(1) rescue $!.message), (M1.new rescue $!.class), (MPlain.new.foo rescue $!.message)] }

# --- attached_object, public_instance_method
t("attached_object") { o = Object.new; [String.singleton_class.attached_object, o.singleton_class.attached_object.equal?(o), (String.attached_object rescue $!.message), String.singleton_class.singleton_class.attached_object, (Module.new.attached_object rescue $!.class), (NilClass.attached_object rescue $!.message)] }
class Pi; def a = 1; protected def b = 1; private def c = 1; end
class Pj < Pi; public :c; end
class Pk; def self.instance_method(n) = raise("not asked"); def z = 1; end
class ToS; def to_str = "z"; end
t("public_instance_method, its own") { [Pk.public_instance_method(:z).name, Pk.public_instance_method(ToS.new).name, (Pk.public_instance_method(:y) rescue $!.message)] }
t("allocate") { [(String.singleton_class.allocate rescue $!.message), (Class.instance_method(:new).bind(Proc).call rescue $!.class)] }
t("public_instance_method") { [Pi.public_instance_method(:a), (Pi.public_instance_method(:b) rescue $!.message), (Pi.public_instance_method(:c) rescue $!.message), (Pi.public_instance_method(:d) rescue $!.message), Pj.public_instance_method("c").name, (Kernel.public_instance_method(:puts) rescue $!.message)].map { |x| x.is_a?(UnboundMethod) ? x.name : x } }
