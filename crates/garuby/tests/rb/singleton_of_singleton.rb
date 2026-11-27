# The singleton class of a singleton class.
class A; end
class B < A; end
s = B.singleton_class
ss = s.singleton_class
p ss, ss.superclass, ss.superclass.superclass, ss.singleton_class?
p ss.singleton_class, ss.singleton_class.superclass
p s.class, ss.class, ss.ancestors.take(4)
class << B
  class << self
    def deep = :deep
  end
end
p B.singleton_class.deep
def s.on_meta = :on_meta
p s.on_meta, B.singleton_class.singleton_methods(false)

o = Object.new
os = o.singleton_class
oss = os.singleton_class
p oss.superclass == Object.singleton_class, oss.singleton_class?
def os.x = 1
p os.x
p BasicObject.singleton_class.singleton_class.superclass
