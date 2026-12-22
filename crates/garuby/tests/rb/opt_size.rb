# opt_size / opt_length: Array, String and Hash do it themselves; the rest is the send, which
# gives the same results (redefinition, visibility, method_missing, errors).
def sz(x) = x.size
def ln(x) = x.length

p sz([1, 2, 3]), ln([]), sz("abc"), ln("あいう"), sz({a: 1, b: 2}), ln({})
p sz("\xe3\x81"), ln("a\xe3\x81b"), sz("\xf0\x9f"), sz("\xe3\x81\x82"), sz("")
p sz(1..4), sz(:sym), ln(:sym), sz(10)

# subclasses
class MyA < Array; end
class MyS < String
  def length = -1
end
p sz(MyA.new([1, 2])), ln(MyS.new("abc")), sz(MyS.new("abc"))

# singleton
a = [1, 2]
def a.size = :single
p sz(a), ln(a), sz([1])

# redefinition and its removal
class Array
  alias_method :orig_size, :size
  def size = :redefined
end
p sz([1]), ln([1])
class Array
  alias_method :size, :orig_size
end
p sz([1]), ln([1])
class String
  alias_method :orig_length, :length
  def length = orig_length * 10
end
p ln("ab"), sz("ab")
class String
  remove_method :length
end
begin
  ln("ab")
rescue NoMethodError => e
  p e.message
end
class String
  alias_method :length, :orig_length
end
p ln("ab")
class Hash
  alias_method :orig_size, :size
  def size = orig_size + 100
end
p sz({a: 1}), ln({a: 1})
class Hash
  alias_method :size, :orig_size
end
p sz({a: 1})

# prepend
module Pre
  def size = super * 2
end
Array.prepend(Pre)
p sz([1, 2, 3]), ln([1, 2, 3])
Hash.prepend(Pre)
p sz({a: 1})
Pre.remove_method :size
p sz([1, 2, 3]), sz({a: 1})

# private, method_missing, respond_to?
class Priv
  private def size = 1
  def self_size = self.size
end
begin
  sz(Priv.new)
rescue NoMethodError => e
  p e.message
end
p Priv.new.self_size
class Ghost
  def method_missing(m, *a) = [:mm, m]
  def respond_to_missing?(m, p = false) = true
end
p sz(Ghost.new), ln(Ghost.new), Ghost.new.respond_to?(:size), [].respond_to?(:length)

# nil: the NoMethodError and its line
begin
  sz(nil)
rescue NoMethodError => e
  p e.message, e.backtrace[0][/:(\d+):/, 1]
end
p nil&.size, [1]&.size, "ab"&.length

# with a block or arguments: not opt_size
class Array
  alias_method :orig_length, :length
  def length(x = 0, &b) = b ? b.call(x) : orig_length
end
p [1, 2].length(5) { |x| x + 1 }, [1, 2].length { 7 }, [1, 2].length

# without a receiver
class Sizer
  def size = 42
  def go = size
end
p Sizer.new.go

# hot (compiled with --jit): then a redefinition
def hot(a, s, h) = a.size + s.length + h.size
r = 0
200.times { |i| r += hot([i], "ab", {i => 1}) }
p r
class Hash
  def size = 1000
end
p hot([1], "ab", {})
