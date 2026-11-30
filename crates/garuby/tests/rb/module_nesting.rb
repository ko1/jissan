# Module.nesting is the lexical scope list of the caller, innermost first.
p Module.nesting
module A
  p Module.nesting
  module B
    p Module.nesting
    class C
      p Module.nesting
      def m = Module.nesting
      def blk = [1].map { Module.nesting }
      class << self
        p Module.nesting
        def sm = Module.nesting
      end
    end
  end
end
p A::B::C.new.m
p A::B::C.new.blk
p A::B::C.sm
module A::B
  p Module.nesting
end
class A::B::C
  p Module.nesting
  D = Module.nesting
end
p A::B::C::D
# class_eval / instance_eval blocks do not change the lexical scope
A.class_eval { p Module.nesting }
A::B::C.class_exec { p Module.nesting }
module A
  p A.class_eval { Module.nesting }
end
# called through a method that is not defined lexically in the module
module X
  def self.n = Module.nesting
end
module Y
  p X.n
  p Module.nesting
end
p Class.nesting
p Module.method(:nesting).arity
