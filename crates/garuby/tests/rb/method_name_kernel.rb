def whoami; __method__; end
p whoami
def outer; [1].map { __method__ }.first; end
p outer
p __method__
class C
  def foo; __method__; end
  alias bar foo
  define_method(:baz) { __method__ }
  def self.cm; __method__; end
end
p C.new.foo, C.new.bar, C.new.baz, C.cm
[1].each { p __method__ }
def deep; [1].map { [2].map { __method__ } }; end
p deep
p C.new.respond_to?(:__method__, true)
