# autoload (docs/autoload.md): when it loads, what it answers without, and what is seen while the file runs.
D = "#{ENV["TMPDIR"] || "/tmp"}/garuby-autoload-#{Process.pid}"
Dir.mkdir(D)
FILES = []
def f(n, s)
  FILES << n
  File.write("#{D}/#{n}.rb", s)
  "#{D}/#{n}.rb"
end
def t(n)
  r = yield
  puts "#{n}: #{r.inspect.gsub(D, "D")}"
rescue Exception => e
  puts "#{n}: #{e.class}: #{e.message.lines.first.to_s.strip.gsub(D, "D")}"
end
$log = []

# --- arguments
module Ar; end
t("lower case") { Ar.autoload :foo, "x" }
t("no name") { Ar.autoload 1, "x" }
t("empty path") { Ar.autoload :Foo, "" }
t("path type") { Ar.autoload :Foo, 3 }
t("arity") { Ar.autoload :Foo }
t("autoload? arity") { Ar.autoload? }
class PathLike; def to_path = "from_to_path"; end
t("to_path") { [Ar.autoload(:Pl, PathLike.new), Ar.autoload?(:Pl), Ar.autoload?("Pl").frozen?] }
class NameLike; def to_str = "Nl"; end
t("to_str of the name") { [Ar.autoload(NameLike.new, "nl"), Ar.autoload?(NameLike.new), (Ar.autoload?(3) rescue $!.message)] }
t("string name") { [Ar.autoload("Sn", "sn"), Ar.autoload?(:Sn)] }
t("frozen") { m = Module.new.freeze; begin; m.autoload(:X, "x"); rescue => e; e.class; end }
t("private / public") { [Module.public_method_defined?(:autoload), Kernel.private_method_defined?(:autoload), Kernel.private_method_defined?(:autoload?)] }

# --- registered again, over a constant, over an entry
module Re; K = 1; autoload :K, "k"; autoload :E, "e1"; autoload :E, "e2"; end
t("again") { [Re.autoload?(:K), Re::K, Re.autoload?(:E), Re.constants.sort] }
t("over an entry") { Re.const_set(:E, 5); [Re.autoload?(:E), Re::E] }
t("class over an entry") { module Re; autoload :C, "/nonexistent/none.rb"; end; begin; module Re; class C; end; end; rescue LoadError => e; e.class; end }
t("remove_const") { module Re; autoload :Rm, "rm"; private_constant :Rm; end; [Re.send(:remove_const, :Rm), Re.const_defined?(:Rm), (Re.const_set(:Rm, 1); Re::Rm)] }

# --- autoload? up the ancestors
class Au1; autoload :X, "xx"; end
class Au2 < Au1; end
module Au3; autoload :Y, "yy"; end
class Au2; include Au3; end
t("autoload? inherit") { [Au2.autoload?(:X), Au2.autoload?(:X, false), Au2.autoload?(:Y), Au2.autoload?(:Z)] }
t("const_defined? does not load") { [Au2.const_defined?(:X), Au2.const_defined?(:X, false), Au2.const_defined?("Y"), defined?(Au2::X), Au2.constants.sort] }

# --- toplevel
f("top", "$log << :top\nclass AlTop; V = 1; end\n")
autoload :AlTop, "#{D}/top.rb"
t("toplevel") { [autoload?(:AlTop), Object.autoload?(:AlTop), defined?(AlTop), $log.dup, AlTop::V, $log.dup, autoload?(:AlTop)] }
f("top2", "$log << :top2\nAlTop2 = 2\n")
Object.autoload(:AlTop2, "#{D}/top2.rb")
t("A::Top loads, then is none") { $log.clear; begin; Ar::AlTop2; rescue NameError => e; [e.message, $log.dup, Object.autoload?(:AlTop2)]; end }
class CbA
  autoload :InBody, "in_body"
  def self.reg = autoload(:Meth, "in_meth")
  def reg = autoload(:Inst, "in_inst")
  def q = autoload?(:Inst)
  class << self
    autoload :Sing, "in_sing"
  end
end
t("Kernel#autoload in a method") { CbA.reg; CbA.new.reg; [CbA.new.q, CbA.autoload?(:InBody), CbA.autoload?(:Meth), CbA.autoload?(:Inst), CbA.singleton_class.autoload?(:Sing)] }

# --- the file raises
f("raises", "$log << :raises\nmodule Fl; class R; A = 1; end; end\nraise 'half way' if $log.count(:raises) < 3\n")
module Fl; end
Fl.autoload(:R, "#{D}/raises.rb")
t("raises 1") { $log.clear; Fl::R }
t("raises: still there") { [Fl.autoload?(:R), Fl.const_defined?(:R), Fl.constants, defined?(Fl::R)] }
t("raises 2") { Fl.const_get(:R) }
t("raises 3") { module Fl; R::A; end }
t("raises: loaded") { [$log.dup, Fl.autoload?(:R)] }
f("loaderr", "require '/nonexistent/zz'\n")
Fl.autoload(:L, "#{D}/loaderr.rb")
t("LoadError") { Fl::L }
t("LoadError: still there") { Fl.autoload?(:L) }
Fl.autoload(:N, "/nonexistent/nn")
t("no file") { [Fl.autoload?(:N), Fl.const_defined?(:N), defined?(Fl::N)] }
t("no file, read") { Fl::N }
f("synerr", "class (\n")
Fl.autoload(:S, "#{D}/synerr.rb")
t("SyntaxError") { begin; Fl::S; rescue SyntaxError => e; [e.class, Fl.autoload?(:S)]; end }

# --- the file does not define it
f("nodef", "$log << :nodef\n")
module Nd; end
Nd.autoload(:X, "#{D}/nodef.rb")
t("does not define") { $log.clear; Nd::X }
t("does not define: gone") { [$log.dup, Nd.autoload?(:X), Nd.const_defined?(:X), Nd.constants] }
Nd.autoload(:X, "#{D}/nodef.rb")
t("feature is loaded already") { [Nd.autoload?(:X), Nd.const_defined?(:X), defined?(Nd::X), Nd.constants] }
t("feature is loaded already, read") { Nd::X }
t("feature is loaded already, lexical") { module Nd; [defined?(X), (X rescue 0)]; end }
f("nodef2", "")
class NdSup; Y = :sup; end
class NdSub < NdSup; end
NdSub.autoload(:Y, "#{D}/nodef2.rb")
t("goes on to the superclass") { [NdSub::Y, NdSub.constants(false)] }
f("rmself", "Nd.send(:remove_const, :Rs)\n")
Nd.autoload(:Rs, "#{D}/rmself.rb")
t("removes itself") { Nd::Rs }
f("cmiss", "")
class Cm; def self.const_missing(n) = [:missing, n]; end
Cm.autoload(:Q, "#{D}/cmiss.rb")
t("const_missing after") { Cm::Q }

# --- seen while the file runs
f("self1", <<~R)
  module Sf
    $log << [autoload?(:A), const_defined?(:A), defined?(A), constants]
    class A
      $log << [Sf.autoload?(:A), Sf.const_defined?(:A), defined?(Sf::A), Sf.const_source_location(:A)&.last, A.name, Sf::A.equal?(self), Sf.const_get(:A).equal?(self)]
      X = 1
    end
    class A; Y = A::X + 1; end
    A.const_set(:Z, 3)
    $log << (autoload?(:A)) << Fiber.new { begin; A::X; rescue StandardError => e; [e.class, e.message]; end }.resume
  end
R
module Sf; end
Sf.autoload(:A, "#{D}/self1.rb")
t("while loading") { $log.clear; r = [Sf::A::Y, Sf::A::Z]; [r, $log.dup] }
f("anon", "Sf.const_set(:An, Class.new)\n$log << Sf::An.name\nSf::An2 = Struct.new(:a)\n$log << Sf::An2.name << Sf::An2.new(1).inspect\n")
Sf.autoload(:An, "#{D}/anon.rb"); Sf.autoload(:An2, "#{D}/anon.rb")
t("names while loading") { $log.clear; [Sf::An2, Sf::An, $log.dup, Sf.autoload?(:An)] }
f("circ1", "$log << :c1\nmodule Sf; class C1 < C2; end; end\n")
f("circ2", "$log << :c2\nmodule Sf; class C2; end; $log << (C1 rescue $!.class); end\n")
Sf.autoload(:C1, "#{D}/circ1.rb"); Sf.autoload(:C2, "#{D}/circ2.rb")
t("circular") { $log.clear; [Sf::C1.superclass, $log.dup, Sf.autoload?(:C1)] }
f("direct", "module Sf; $log << autoload?(:Dr); class Dr; $log << Sf.autoload?(:Dr); end; $log << autoload?(:Dr); end\n")
Sf.autoload(:Dr, "#{D}/direct.rb")
t("required by its path") { $log.clear; [require("#{D}/direct.rb"), $log.dup, Sf::Dr, Sf.autoload?(:Dr)] }

# --- several of one file
f("many", "module Mn; A = 1; B = 2; $log << autoload?(:A) << autoload?(:C); private_constant :B; end\n")
module Mn; end
%i[A B C].each { |n| Mn.autoload(n, "#{D}/many.rb") }
t("several") { $log.clear; [Mn::A, Mn.constants.sort, (Mn::B rescue $!.message), Mn.autoload?(:C), (Mn::C rescue $!.message), $log.dup] }
f("many2", "module Mn; D = 1; E = 2; end\n")
Mn.autoload(:D, "#{D}/many2.rb"); Mn.autoload(:E, "#{D}/many2.rb")
Mn.send(:private_constant, :D, :E)
t("private before") { [(Mn::D rescue $!.message), Mn.autoload?(:D) ? 1 : 0, Mn.const_get(:D), (Mn::D rescue $!.message), (Mn::E rescue $!.message), Mn.module_eval("[D, E]")] }

# --- warnings
f("nowarn", "module Wn; end\n")
module Wn; end
Wn.autoload(:X, "#{D}/nowarn.rb")
$stderr = Class.new { def write(*a) = ($log.concat(a); 0) }.new
t("-w") { $log.clear; v, $VERBOSE = $VERBOSE, true; begin; Wn::X; rescue NameError; end; $VERBOSE = v; $log.map { |x| x.gsub(D, "D").sub(/^\S*: /, "") } }
f("twice", "module Wn; T = 1; T = 2; end\n")
Wn.autoload(:T, "#{D}/twice.rb")
t("set twice") { $log.clear; [Wn::T, $log.size] }
$stderr = STDERR

# --- const_source_location, dup, const_get by a path, ||=
module Lo; end
Lo.autoload(:X, "#{D}/lo.rb"); LINE = __LINE__
f("lo", "\n\nmodule Lo; X = 1; end\n")
t("const_source_location") { a = Lo.const_source_location(:X); Lo::X; b = Lo.const_source_location(:X); [a[1] == LINE, File.basename(b[0]), b[1]] }
f("du", "module Du; X = [1]; end\n")
module Du; end
Du.autoload(:X, "#{D}/du.rb")
t("dup") { d = Du.dup; [d.autoload?(:X), d.constants, Du::X, (d::X rescue $!.class)] }
f("pa", "module Pa; module In; V = 7; end; end\n")
module Pa; end
Pa.autoload(:In, "#{D}/pa.rb")
t("path") { [Object.const_defined?("Pa::In"), Pa.autoload?(:In) ? 1 : 0, Object.const_defined?("Pa::In::V"), Pa.autoload?(:In), Object.const_get("Pa::In::V")] }
f("oo", "module Pa; Oo = 8; end\n")
Pa.autoload(:Oo, "#{D}/oo.rb")
t("||=") { Pa::Oo ||= 9; Pa::Oo }
t("inherited") { module In3; end; f("in3", "module In3; W = 1; end"); In3.autoload(:W, "#{D}/in3.rb"); c = Class.new { include In3; def w = self.class::W }; c.new.w }

# --- the inline cache: a constant found further out, then an autoload nearer
X9 = :outer
module Ic; def self.get = X9; end
f("ic", "module Ic; X9 = :inner; end\n")
t("cache") { a = Array.new(50) { Ic.get }.uniq; Ic.autoload(:X9, "#{D}/ic.rb"); b = Array.new(50) { Ic.get }.uniq; Ic.send(:remove_const, :X9); [a, b, Array.new(50) { Ic.get }.uniq] }

# --- an entry whose feature is loaded and that has no value ends the search of the scopes around
f("stale", "")
require "#{D}/stale.rb"
XS = :top
module St; XS = :outer; class C; autoload :XS, "#{D}/stale.rb"; def self.v = XS; def self.d = defined?(XS); end; end
t("stale entry") { [St::C.v, St::C.v, St::C.d, (St::C::XS rescue $!.message), St::C.const_get(:XS)] }
# --- the file sets one nearer too: this once the entry's
f("near", "module Nr; class In; XN = :near; end; XN = :entry; end\n")
module Nr; class In; def self.v = XN; end; end
Nr.autoload(:XN, "#{D}/near.rb")
t("a nearer one") { [Nr::In.v, Nr::In.v, Nr::In.v] }
class Iev; end
t("instance_eval") { Iev.new.instance_eval { autoload(:Qe, "zz") }; [Iev.autoload?(:Qe), Object.autoload?(:Qe)] }

# --- `require` as the program has it
module Kernel
  alias __require require
  def require(x) = (($req ||= []) << File.basename(x); __require(x))
end
f("rq", "module Pa; Rq = 1; end\n")
Pa.autoload(:Rq, "#{D}/rq.rb")
t("require overridden") { [Pa::Rq, $req] }
module Kernel
  def require(x) = (__require(x); nil)
end
f("rq2", "module Pa; Rq2 = 1; end\n")
Pa.autoload(:Rq2, "#{D}/rq2.rb")
t("require that gives nil") { Pa::Rq2 }
module Kernel
  def require(x) = x.start_with?("ev:") ? (eval(x[3..], TOPLEVEL_BINDING); true) : __require(x)
end
module Ev; end
Ev.autoload(:A, "ev:Ev::A = 1; $evn = [Ev::A, defined?(Ev::A), Ev.autoload?(:A)]")
t("require that evaluates: =") { [Ev::A, $evn] }
Ev.autoload(:B, "ev:module Ev; class B; end; end")
t("require that evaluates: class") { Ev::B }
Ev.autoload(:C, "ev:module Ev; module C; end; end")
t("require that evaluates: module") { [(module Ev; C; end), 1] }
module Kernel; alias require __require; end

# --- autoload_relative, $LOAD_PATH
$LOAD_PATH.unshift D
f("lp_x", "class LpX; end\n")
autoload :LpX, "lp_x"
t("by $LOAD_PATH") { [autoload?(:LpX), LpX, autoload?(:LpX)] }
$LOAD_PATH.shift
f("rel", "module Pa; autoload_relative :Rel, 'rel_x'; end\n"); f("rel_x", "module Pa; Rel = 6; end\n")
require "#{D}/rel.rb"
t("autoload_relative") { [Pa.autoload?(:Rel), Pa::Rel] }

FILES.uniq.each { |n| File.unlink("#{D}/#{n}.rb") }
Dir.rmdir(D)
