# Constants made at their first reference, after a deprecate_constant, by every way to ask for one.
class Dep; X = 1; deprecate_constant :X; end
p Object.const_defined?(:Mutex), defined?(Queue), defined?(SystemExit), defined?(::ObjectSpace), defined?(Thread::Mutex)
p defined?(File::RDONLY), defined?(IO::SEEK_SET), defined?(IO::NOPE), defined?(File::Constants)
p Math, Dep.const_get(:ObjectSpace), Object.const_get("Thread::Queue"), Dep.const_defined?(:RbConfig)
module Zq; p Time, ConditionVariable, Random; end
p Object.const_get(:SignalException), IO::RDONLY, File::NULL, File::SEEK_END, Rational, Complex, Dir, Encoding::UTF_8
p (Object.const_get(:NoSuchOne) rescue $!.message), (Dep.const_get(:Mutex, false) rescue $!.message), (Comparable::Mutex rescue $!.message)
p TOPLEVEL_BINDING.class, Interrupt.superclass, Dep::X
class Object; def self.const_missing(n) = [:missing, n]; end
p NoSuchTwo, SizedQueue, Object.const_get(:NoSuchThree)
