# which calls of `new` are in a backtrace: CRuby hides `Class#new` where the call is an
# `opt_new` (a send named `new` without a block or a block argument), shows it elsewhere
def labels(a) = a.map { |l| l[/'(.*)'/, 1] }
# the frames under the test's block (`count`: only how many, their labels are not CRuby's: todo)
def show(name, count = false)
  2.times do
    r = begin
      yield
    rescue => e
      labels(e.backtrace)
    end
    r = r.take_while { |l| l !~ /Integer#times|block in Object#show/ }
    puts "#{name}: #{count ? r.size : r.join(" < ")}"
  end
end
def three(name)
  r = nil
  60.times { r = yield }
  puts "#{name}: #{r.inspect}"
end

class Foo
  def initialize(*a, **k) = raise("x")
  class << self
    alias make new
    def by_self = new
    def by_self_dot = self.new
    def by_self_block = new { }
    def by_send = send(:new)
    def by_vcall_args = new(1)
    private def priv_new = new(1, 2)
    def by_priv = priv_new
  end
end
class Sub < Foo
  def self.new(*a) = super
end
class SubZ < Foo
  def self.new(*a) = super()
end
class SubB < Foo
  def self.new(*a, &b) = super(*a, &b)
end
class SubInit < Foo
  def initialize(*) = super
end

A1 = [1, 2]
K1 = { a: 1 }
PR = proc { }
def plain = Foo.new
def args = Foo.new(1, 2)
def splat = Foo.new(*A1)
def kw = Foo.new(a: 1)
def kwsplat = Foo.new(**K1)
def both = Foo.new(1, *A1, a: 1, **K1)
def block = Foo.new { }
def do_block
  Foo.new do |x| x end
end
def blockarg = Foo.new(&PR)
def nilarg = Foo.new(&nil)
def splat_blockarg = Foo.new(*A1, &PR)
def anon_block(&) = Foo.new(&)
def anon_rest(*) = Foo.new(*)
def anon_kw(**) = Foo.new(**)
def fwd(...) = Foo.new(...)
def fwd1(a, ...) = Foo.new(a, ...)
def fwd_in_block(...) = [1].each { Foo.new(...) }
def fwd_send(...) = Foo.send(:new, ...)
def safe = Foo&.new
def safe_block = Foo&.new { }
def sent = Foo.send(:new)
def under_send = Foo.__send__(:new, 1)
def sent_block = Foo.send(:new) { }
def psent = Foo.public_send(:new)
def meth = Foo.method(:new).call
def meth_sq = Foo.method(:new)[1]
def umeth = Class.instance_method(:new).bind_call(Foo)
def sym_proc = [Foo].map(&:new)
def aliased = Foo.make
def aliased_args = Foo.make(1, 2)
def aliased_block = Foo.make { }
def supered = Sub.new
def supered_z = SubZ.new(1)
def supered_b = SubB.new(1)
def super_init = SubInit.new(1)
def in_block = [1].each { Foo.new }
def rescued = (Foo.new rescue raise)
def in_ensure
  Foo.new
ensure
  1
end
def in_string = "a#{Foo.new}"
def in_array = [Foo.new, 1]
def as_arg = p(Foo.new)
def opasgn(x = nil) = (x ||= Foo.new)
def cond = Foo.new ? 1 : 2
def evaled = eval("Foo.new")
def inst_ev = Foo.instance_eval { new }
def inst_ev_block = Foo.instance_eval { new { } }
def inst_exec = Foo.instance_exec(1) { |x| new(x) }
define_method(:defined) { Foo.new }
def by_var(c = Foo) = c.new
def thn = Foo.then { _1.new }

%i[plain args splat kw kwsplat both block do_block blockarg nilarg splat_blockarg anon_block anon_rest anon_kw
   fwd safe safe_block sent under_send sent_block psent meth meth_sq umeth sym_proc
   aliased aliased_args aliased_block supered supered_z supered_b super_init in_block rescued in_ensure
   in_string in_array as_arg opasgn cond evaled inst_ev inst_ev_block inst_exec defined by_var thn].each do |m|
  show(m) { __send__(m) }
end
show("fwd args") { fwd(1, a: 2) }
show("fwd block") { fwd(1) { } }
show("fwd1") { fwd1(1, 2) }
show("fwd_in_block") { fwd_in_block(1) }
show("fwd_send") { fwd_send(1) }
%i[by_self by_self_dot by_self_block by_send by_vcall_args by_priv].each { |m| show(m) { Foo.__send__(m) } }

# hot: the machine code makes the object
def hot(name, n = 60)
  r = nil
  n.times do
    yield
  rescue => e
    r = labels(e.backtrace)
  end
  puts "hot #{name}: #{r.take_while { |l| l !~ /Integer#times|block in Object#hot/ }.join(" < ")}"
end
class Two
  def initialize(n) = (raise "y" if n)
  class << self
    alias make new
  end
end
def two(n) = Two.new(n)
def two_alias(n) = Two.make(n)
def two_block(n) = Two.new(n) { }
def two_send(n) = Two.send(:new, n)
def two_arg(n, &b) = Two.new(n, &b)
i = 0
%i[two two_alias two_block two_send two_arg].each { |m| i = 0; hot(m) { __send__(m, (i += 1) == 59) } }

# caller_locations: the numbers of the frames
class Bar
  attr_reader :v
  def initialize = @v = [caller_locations(1, 1)[0].label, caller_locations(2, 1)[0].label, caller_locations(3, 1)[0].label]
  class << self
    alias make new
  end
end
def b_plain = Bar.new
def b_block = Bar.new { }
def b_send = Bar.send(:new)
def b_alias = Bar.make
three("plain") { b_plain.v }
three("block") { b_block.v }
three("send") { b_send.v }
three("alias") { b_alias.v }
class Cal
  attr_reader :v
  def initialize = @v = caller(0, 3).map { |l| l[/'(.*)'/, 1] }
end
def c_plain = Cal.new
def c_block = Cal.new { }
three("caller plain") { c_plain.v }
three("caller block") { c_block.v }

# builtin classes: Array and Class have a `new` of their own, which is a frame in every form
def class_block = Class.new { raise "x" }
def class_sup_block = Class.new(String) { raise "x" }
def array_block = Array.new(1) { raise "x" }
def array_err = Array.new(-1)
def array_send = Array.send(:new, -1)
def class_err = Class.new(3)
def class_err_block = Class.new(3) { }
def sclass_err = Foo.singleton_class.new
class Ha < Hash
  def initialize(*) = raise("x")
end
class Str2 < String
  def initialize(*) = raise("x")
end
class Ar < Array
  def initialize(*) = raise("x")
end
def hash_sub_block = Ha.new { }
def str_sub_block = Str2.new("a") { }
def ar_sub = Ar.new
def ar_sub_block = Ar.new { }
%i[class_block class_sup_block array_block array_err array_send class_err class_err_block sclass_err
   hash_sub_block str_sub_block ar_sub ar_sub_block].each { |m| show(m, true) { __send__(m) } }
def module_block = Module.new { raise "x" }
puts module_block rescue p labels($!.backtrace).include?("Class#new")
def object_err = Object.new(1)
def object_err_block = Object.new(1) { }
def basic_err = BasicObject.new(1)
def int_err = Integer.new
def hash_sub = Ha.new
def str_sub = Str2.new("a")
def str_err = String.new(1)
class Ex < StandardError
  def initialize(*) = raise(ArgumentError, "x")
end
def ex_new = Ex.new
%i[object_err object_err_block basic_err int_err hash_sub str_sub str_err ex_new].each { |m| show(m) { __send__(m) } }
