# f(**h) with an empty h passes nothing (not an empty Hash as a positional argument).
def any(*a) = a
def none = :none
def one(x) = x
def opt(x = :default) = x
def kw(**k) = k
h = {}
p any(**h)
p any(1, **h)
p any(1, **h, **{})
p none(**h)
p opt(**h)
p kw(**h)
p any(**{ a: 1 })
p any(1, **{ a: 1 }, **h)
p one(**{ a: 1 })
p((one(**h) rescue $!.message))
p any(*[1, 2], **h)
p any(**h, a: 2)
def blk = yield(**{})
p(blk { |*a| a })
class S
  def m(*a) = a
end
class T < S
  def m(*) = super(**{})
end
p T.new.m(1)
