class C
  def boom = [1].each { |x| raise "x" }
  def self.s = raise("y")
end
module M; def self.m = C.s; end
class D; define_method(:z) { raise "q" }; end

def desc(l) = [File.basename(l.path), l.lineno, l.label, l.base_label, File.basename(l.absolute_path), File.basename(l.to_s)]

e = RuntimeError.new("a")
p e.backtrace_locations
begin; C.new.boom; rescue => e; end
l = e.backtrace_locations
p l.class, l.size, l[0].class, l.map { desc(_1) }
p l[0].inspect == l[0].to_s.inspect, e.backtrace_locations.equal?(e.backtrace_locations)
p e.backtrace_locations.map(&:to_s) == e.backtrace
begin; M.m; rescue => e; end
p e.backtrace_locations.map(&:label), e.backtrace_locations.map(&:base_label)
begin; D.new.z; rescue => e; end
p e.backtrace_locations.map(&:label)
begin; class C; raise "k"; end; rescue => e; end
p e.backtrace_locations.map(&:label)
begin; Integer("z"); rescue => e; end
p e.backtrace_locations.map { [_1.lineno, _1.label] }
e = RuntimeError.new("b"); e.set_backtrace(["a:1"])
begin; raise e; rescue => e2; end
p e2.backtrace_locations, e2.backtrace
p Thread::Backtrace::Location.respond_to?(:new), Thread::Backtrace::Location.ancestors.take(2)
p l.map { _1.lineno }

def a = b
def b = [caller_locations(0).map { desc(_1) }, caller_locations(1, 1).map(&:label), caller_locations(1..2).map(&:label),
         caller_locations(0, 0), caller_locations(100), caller(0).map { File.basename(_1) }, caller(1, 1).map { File.basename(_1) }, caller(2..).map { File.basename(_1) }]
p a
p [1].map { caller_locations(0).map(&:label) }
begin; caller_locations(-1); rescue ArgumentError => e; p e.message; end
begin; caller(0, -1); rescue ArgumentError => e; p e.message; end
