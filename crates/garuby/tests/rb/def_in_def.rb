# `def` inside a method defines in the class of the lexical scope, when the method runs.
class C
  def m
    def n
      :n
    end
    :m
  end

  def self.s
    def t = :t
  end

  class << self
    def u
      def v = :v
    end
  end
end

c = C.new
p c.respond_to?(:n)
p c.m
p c.n
C.s
p c.t
C.u
p C.v
p c.respond_to?(:v)

def top
  def inner = :inner
end
p top
p 1.inner

module M
  def self.setup
    [1].each { def from_block = :from_block }
  end
end
M.setup
p M.method_defined?(:from_block)

# Defining again replaces the method.
class Counter
  def make(x)
    eval_x = x
    def value = :redefined
    eval_x
  end
end
k = Counter.new
p k.make(1)
p k.value
