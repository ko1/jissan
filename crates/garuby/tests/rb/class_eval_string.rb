# Paths are shown relative to this directory (tests/run.rs gives the full path).
DIR = __FILE__.include?("/") ? __FILE__.sub(/[^\/]*\z/, "") : "//"
def rel(x) = x.inspect.gsub(DIR, "")
class Foo
  K = 1
  private
  def self.go
    class_eval("def pubm; end")
  end
end
Foo.go
p Foo.public_method_defined?(:pubm)
p Foo.class_eval("Module.nesting")
p Foo.class_eval("K")
p Foo.new.instance_eval("Module.nesting")
p Foo.new.instance_eval("K")
def rr; Foo.class_eval("return 5"); 6; end; p((rr rescue $!))
def m; x = 3; Foo.class_eval("x + 1"); end
p m
def y1; Foo.class_eval("yield"); end
p (y1 { 7 } rescue $!)
p (1.instance_eval("def im; end") rescue $!)
o = Object.new
o.instance_eval("def sm; 9; end")
p o.sm
p Foo.class_eval("[__FILE__, __LINE__]", "zz.rb", 40)
puts rel(Foo.class_eval("[__FILE__, __LINE__]"))
puts rel(o.instance_eval("[__FILE__, __LINE__]"))
begin; Foo.module_eval("raise 'x'"); rescue => e; puts rel(e.backtrace.first(3)); end
begin; o.instance_eval("raise 'x'"); rescue => e; puts rel(e.backtrace.first(3)); end
p Foo.class_eval("private; def pv; end; self")
p Foo.public_method_defined?(:pv), Foo.private_method_defined?(:pv)
p Foo.class_eval("def zz; end; public_method_defined?(:zz)")
p 1.instance_eval("self + 1")
p (Foo.class_eval(1) rescue $!)
p (Foo.class_eval("a", "b", 1, 2) rescue $!)
p (Foo.class_eval("1") { } rescue $!)
p Foo.class_eval("@@cv = 3; @@cv")
p Foo.class_variable_get(:@@cv)
module Outer
  Z = 2
  class Bar
    private
    Foo.class_eval("def q; end")
    p Foo.public_method_defined?(:q)
    p Foo.class_eval("Module.nesting")
    p Foo.class_eval("Z") rescue p $!
    p Foo.new.instance_eval("Module.nesting")
    p Object.new.instance_eval("Module.nesting")
    p 1.instance_eval("Module.nesting")
    p Foo.new.instance_eval("Z") rescue p $!
    def iq; end
  end
end
p Outer::Bar.private_method_defined?(:iq)
o = Object.new
def o.foo; :sing; end
p o.instance_eval("K2 = 5; K2")
p o.singleton_class.const_defined?(:K2, false), Object.const_defined?(:K2)
p Foo.class_eval("K3 = 6; K3"), Foo.const_defined?(:K3, false)
p 1.instance_eval("K4 = 7") rescue p $!
p Foo.instance_eval("self")
Foo.instance_eval("def cm; :cm; end")
p Foo.cm
p Foo.class_eval("def self.cm2; :cm2; end; cm2")
p 1.instance_eval { Module.nesting }
p Foo.class_eval { Module.nesting }
module M2; end
M2.module_eval("module_function; def mf; 1; end")
p M2.mf
p Foo.class_eval("alias q2 q; instance_method(:q2).name")
Foo.class_eval("__method__.inspect").then { p _1 }
def mm; Foo.class_eval("__method__"); end
p mm
# fileutils.rb's form: a block in a module body, a heredoc with the file and line, `super` with arguments.
module Base
  def cp(*args, **options) = [:cp, args, options]
  def mv(*args, **options) = [:mv, args, options]
end
module Verbose
  include Base
  names = [:cp, :mv]
  names.each do |name|
    module_eval(<<-EOS, __FILE__, __LINE__ + 1)
      def #{name}(*args, **options)
        super(*args, **options, verbose: true)
      end
    EOS
  end
  private(*names)
  extend self
end
p Verbose.send(:cp, 1, 2, a: 3)
Foo.class_eval(<<-EOS, __FILE__, __LINE__ + 1)
  def fl = [__FILE__, __LINE__]
EOS
puts rel(Foo.new.fl)
o3 = Object.new
v = 10
o3.instance_eval("@iv = v + 1")
p o3.instance_variable_get(:@iv)
p Foo.instance_eval("[self, v]")
begin
  Foo.class_eval("1 +", "se.rb", 7)
rescue SyntaxError => e
  p e.message.lines.first
end
50.times { |i| Foo.class_eval("def g#{i}; #{i}; end") }
p Foo.new.g49
p Foo.module_eval("binding").local_variable_get(:v)
