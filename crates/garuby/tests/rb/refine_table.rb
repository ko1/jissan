# Where refinements are seen (docs/refinements.md 4): a line for each kind of call.
class C
  def foo; "C#foo"; end
  def ==(o); "C=="; end
  def pub; "C#pub"; end
  def to_str; "C#to_str"; end
  private def priv; "C#priv"; end
  protected def prot; "C#prot"; end
end
class Foo2; end
module Mx; def mfoo; "Mx#mfoo"; end; end
class IncM; include Mx; end
class Cmp; attr_reader :v; def initialize(v); @v=v; end; end
OBJ = Object.new
module R
  refine C do
    def foo; "R(" + super + ")"; end
    def bar; "R#bar"; end
    def pub; "R#pub"; end
    def priv; "R#priv"; end
    def +(o); "R+#{o}"; end
    def -@; "R-@"; end
    def [](i); "R[#{i}]"; end
    def []=(i, v); $aset = "R[#{i}]=#{v}"; end
    def !; "R!"; end
    def ==(o); "R=="; end
    def ===(o); $eqq = "R==="; true; end
    def =~(o); "R=~"; end
    def <=>(o); "R<=>"; end
    def call(*a); "Rcall#{a}"; end
    def to_s; "R#to_s"; end
    def inspect; "R#inspect"; end
    def to_proc; proc { |x| "R#to_proc #{x}" }; end
    def to_a; [1, :R]; end
    def to_ary; [2, :R]; end
    def to_hash; {R: 1}; end
    def each; yield 1; yield :R; end
    def coerce(o); [100, 1]; end
    def method_missing(n, *a); "Rmm:#{n}"; end
    def respond_to_missing?(n, p); true; end
    def respond_to?(n, p=false); "Rrespond"; end
    def hash; 1; end
    def eql?(o); true; end
    def deconstruct; [1, 2]; end
    def deconstruct_keys(k); {a: 1}; end
    def initialize; $init = "R#initialize"; end
    def w=(v); $w = "Rw=#{v}"; end
    def w; $w; end
    def equal?(o); "Requal?"; end
    def nil?; "Rnil?"; end
    def then; "Rthen"; end
    def freeze; "Rfreeze"; end
    attr_accessor :acc
    private def rpriv; "R#rpriv"; end
    public
    def callrpriv; rpriv; end
    protected def rprot; "Rprot"; end
    alias baz bar
  end
  refine C.singleton_class do
    def cm; "R.cm"; end
    def new2; new; end
    def ===(o); true; end
    def const_missing(n); "Rcm"; end
  end
  refine Integer do
    def +(o); "I+"; end
    def -(o); "I-"; end
    def *(o); "I*"; end
    def <(o); "I<"; end
    def ==(o); "I=="; end
    def [](o); "I[]"; end
    def &(o); "I&"; end
    def <<(o); "I<<"; end
    def to_s; "I#to_s"; end
    def times; "Itimes"; end
    def size; "Isize"; end
    def succ; "Isucc"; end
    def !; "I!"; end
    def -@; "I-@"; end
    def ===(o); $ieqq = 1; true; end
    def zork; "Izork"; end
  end
  refine Array do
    def each; "Aeach"; end
    def [](i); "A[]"; end
    def []=(i,v); $a = "A[]="; end
    def <<(i); "A<<"; end
    def size; "Asize"; end
    def length; "Alength"; end
    def max; "Amax"; end
    def min; "Amin"; end
    def pack(x); "Apack"; end
    def include?(x); "Ainclude"; end
    def hash; "Ahash"; end
    def sum; "Asum"; end
    def map; "Amap"; end
    def first; "Afirst"; end
    def empty?; "Aempty"; end
  end
  refine Hash do
    def [](k); "H[]"; end
    def []=(k,v); $h = "H[]="; end
    def each; "Heach"; end
  end
  refine String do
    def to_s; "S#to_s"; end
    def freeze; "Sfreeze"; end
    def -@; "S-@"; end
    def =~(o); "S=~"; end
    def ==(o); "S=="; end
    def +(o); "S+"; end
    def %(o); "S%"; end
  end
  refine NilClass do
    def nfoo; "Nfoo"; end
    def nil?; "Nnil?"; end
    def to_s; "Nto_s"; end
    def to_a; [:N]; end
    def &(o); "N&"; end
    def !; "N!"; end
  end
  refine Symbol do
    def to_proc; proc { "Sym#to_proc" }; end
  end
  refine Kernel do
    def kfoo; "Kfoo"; end
    def puts2(x); "Kputs2"; end
    def block_given?; "Kbg"; end
    def lambda; "Klambda"; end
    def raise(*a); "Kraise"; end
  end
  refine Object do
    def ofoo; "Ofoo"; end
  end
  refine BasicObject do
    def bofoo; "BOfoo"; end
    def !=(o); "BO!="; end
  end
  refine Mx do
    def mfoo; "R" + super; end
    def mbar; "Rmbar"; end
  end
  refine Proc do
    def call(*a); "Pcall"; end
    def ===(o); $peqq=1; true; end
  end
  refine Cmp do
    def <=>(o); v <=> o.v; end
    def ==(o); "cmp=="; end
    include Comparable rescue $incerr = $!
  end
  refine OBJ.singleton_class do
    def sfoo; "Rsfoo"; end
  end
end
using R
$out = []
def t(name)
  v = begin; yield; rescue Exception => e; $!.class.name.to_s.dup.concat(": ", e.message.lines.first.to_s.chomp); end
  print(name, " => ", v.method(:inspect).unbind.bind_call(v), "\n")
end
c = C.new
t("call") { c.foo }
t("new method") { c.bar }
t("&.") { c&.bar }
t("+") { c + 1 }
t("+=") { d = c; d += 1; d }
t("-@") { -c }
t("[]") { c[1] }
t("[]=") { c[1] = 2; $aset }
t("[]+=") { c[1] += 2; $aset }
t("[]||=") { c[1] ||= 2 }
t("!") { !c }
t("not") { not c }
t("!=") { c != 1 }
t("==") { c == 1 }
t("=~") { c =~ 1 }
t("!~") { c !~ 1 }
t("<=>") { c <=> 1 }
t(".()") { c.(1) }
t("attr op=") { c.w += "x"; $w }
t("attr ||=") { $w = nil; c.w ||= 3; $w }
t("interp") { "a#{c}b" }
t("interp int") { "a#{1}b" }
t("interp str") { "a#{"x"}b" }
t("interp nil") { "a#{nil}b" }
t("interp sym") { :"a#{c}b" }
t("&:sym") { [c].map2(&:bar) rescue [c].each_entry.to_a.collect(&:bar) }
t("&:sym yield") { def y1(x); yield x; end; y1(c, &:bar) }
t("&:sym int") { y1(3, &:zork) }
t("&sym var") { s = :bar; y1(c, &s) }
t("&obj to_proc") { y1(1, &c) }
t(":sym.to_proc") { :bar.to_proc.call(c) }
t("method(:y1).call(&:sym)") { method(:y1).call(c, &:bar) }
t("send") { c.send(:bar) }
t("send str") { c.send("bar") }
t("__send__") { c.__send__(:bar) }
t("public_send") { c.public_send(:bar) }
t("send priv") { c.send(:rpriv) }
t("public_send priv") { c.public_send(:rpriv) }
t("respond_to? R") { c.respond_to?(:bar) }
t("respond_to? obj") { 3.respond_to?(:zork) }
t("method") { c.method(:bar).call }
t("method owner") { c.method(:bar).owner.inspect }
t("method super") { c.method(:foo).super_method.call }
t("method unbind") { c.method(:foo).unbind.inspect.sub(/ \/.*:/, " F:") }
t("instance_method") { C.instance_method(:bar).bind(c).call }
t("instance_methods") { C.instance_methods(false).sort }
t("method_defined?") { C.method_defined?(:bar) }
t("methods") { c.methods(false) }
t("String()") { String(c) }
t("splat nil") { [*nil] }
t("**") { def kw(**k); k; end; kw(**c) }
t("for") { r = []; for x in c; r.push x; end; r }
t("for array") { r = []; for x in [1]; r.push x; end; r }
t("array each") { [1].each { 5 } }
t("case when") { $eqq = nil; case 1; when c then $eqq; else "no"; end }
t("case when splat") { $eqq = nil; case 1; when *[c] then $eqq; else "no"; end }
t("case when int") { $ieqq = nil; case 5; when 6 then "yes"; else "no"; end }
t("case when class") { case 5; when C then "yes"; else "no"; end }
t("case in value") { case 1; in ^c then "yes"; else "no"; end }
t("case in int") { case 7; in 8 then "yes"; else "no"; end }
t("case in keys") { case c; in {a:} then a; else "no"; end }
t("sort") { [Cmp.new(2), Cmp.new(1)].sort.map2 }
t("sort2") { [Cmp.new(2), Cmp.new(1)].sort { |a, b| a <=> b }.collect { |z| z.v } }
t("coerce") { 1.0 + c }
t("p/inspect") { [c].inspect == nil; [c].inspect.sub(/0x\h+/, "XX") }
t("inspect direct") { c.inspect }
t("method_missing") { c.undefined_thing }
t("defined?") { defined?(c.bar) }
t("defined? fcall") { defined?(kfoo) }
t("defined? undefined") { defined?(c.undefd) }
t("private call self") { c.callrpriv }
t("private call ext") { c.rpriv }
t("protected ext") { c.rprot }
t("override private w/ public") { c.priv }
t("attr_accessor") { c.acc = 4; c.acc }
t("alias in refine") { c.baz }
t("singleton refine") { C.cm }
t("new/initialize") { $init = nil; C.new; $init }
t("const_missing") { C::Nope }
t("Int +") { 1 + 2 }
t("Int -") { 1 - 2 }
t("Int *") { 1 * 2 }
t("Int <") { 1 < 2 }
t("Int ==") { 1 == 2 }
t("Int !=") { 1 != 2 }
t("Int []") { 1[2] }
t("Int &") { 1 & 2 }
t("Int <<") { 1 << 2 }
t("Int !") { !1 }
t("Int -@") { x = 1; -x }
t("Int +=") { x = 1; x += 1; x }
t("Int size") { 1.size }
t("Int succ") { 1.succ }
t("Int times") { 1.times { } }
t("if !") { if !1 then "then" else "else" end }
t("unless ==") { unless 1 == 1 then "then" else "else" end }
t("while <") { i = 0; while 5 < 3; i = i.pred; break if i.pred.pred.pred.to_f.to_i.eql?(-8); end; i }
t("Ary []") { [1][0] }
t("Ary []=") { a = [1]; a[0] = 1; $a }
t("Ary <<") { [1] << 1 }
t("Ary size") { [1].size }
t("Ary length") { [1].length }
t("Ary max") { [1,2].max }
t("Ary min") { [1,2].min }
t("Ary pack") { [1].pack("C") }
t("Ary include?") { [1].include?(3) }
t("Ary hash") { [1].hash }
t("Ary first") { [1].first }
t("Ary empty?") { [1].empty? }
t("Hash []") { {a: 1}[:a] }
t("Hash [str]") { {"a" => 1}["a"] }
t("Hash []=") { h = {}; h["a"] = 1; $h }
t("Str freeze") { "a".freeze }
t("Str -@") { -"a" }
t("Str =~") { "a" =~ /a/ }
t("Rx =~ str") { /a/ =~ "a" }
t("Str ==") { "a" == "a" }
t("Str + ") { "a" + "b" }
t("Str %") { "a" % [] }
t("nil method") { nil.nfoo }
t("nil.nil?") { nil.nil? }
t("nil&") { nil & 1 }
t("!nil") { !nil }
t("Kernel fcall") { kfoo }
t("Kernel self.") { self.kfoo }
t("Kernel on obj") { 3.kfoo }
t("block_given?") { block_given? }
t("lambda") { lambda { 1 } }
t("raise") { raise "x" }
t("Object") { 3.ofoo }
t("BasicObject") { 3.bofoo }
t("BasicObject inst") { BasicObject.new.bofoo }
t("module incl") { IncM.new.mfoo }
t("module incl new") { IncM.new.mbar }
t("Proc call") { proc { 1 }.call }
t("Proc .()") { proc { 1 }.(1) }
t("Proc []") { proc { 1 }[1] }
t("Proc yield") { y1(1) { 9 } }
t("singleton obj") { OBJ.sfoo }
t("super in refine") { c.foo }
t("incerr") { $incerr.class.name + $incerr.message }
t("hash key") { {c => 1}.key?(C.new) }
t("uniq") { [c, C.new].uniq.length }
t("array ==") { [c].eql?([C.new]) }
t("equal?") { c.equal?(1) }
t("nil?") { c.nil? }
t("then") { c.then }
t("instance_eval blk") { c.instance_eval { bar } }
t("instance_exec blk") { c.instance_exec { rpriv } }
t("class_eval blk") { C.class_eval { new.bar } }
t("instance_eval str") { c.instance_eval("bar") }
t("eval") { eval("c.bar") }
t("binding.eval") { binding.eval("c.bar") }
t("BINDING eval") { b = binding; eval("c.bar", b) }
t("define_method") { C.define_singleton_method(:zz) { new.bar }; C.zz }
t("lambda lit") { ->(x) { x.bar }.(c) }
t("Fiber") { Fiber.new { c.bar }.resume }
t("Enumerator") { c.to_enum(:each).to_a }
t("inject(:+)") { [1, 2].inject(:+) }
t("inject(:zork)") { [c, c].inject(:+) }
t("map(&:zork)") { {a: 1}.values.collect(&:zork) }
t("tap") { c.tap { |x| $q = x.bar }; $q }
t("method ref on &method") { [c].collect(&c.method(:+)) }
t("Array()") { Array(c).equal?(c) || Array(c).max }
t("masgn") { a, b = c; [a.equal?(c), b] }
t("splat arg") { def sp(*a); a.first; end; sp(*c) }
t("END") { :end }
