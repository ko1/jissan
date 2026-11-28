# Kernel#warn: goes through Warning.warn; category:, uplevel:, puts-like joining.
def Warning.warn(msg, category: nil)
  print "W<#{msg.split(__FILE__).join("F").inspect} #{category.inspect}>\n"
end
p warn
p warn("a")
p warn("a", "b\n", ["c", ["d"]], nil, 1, :s)
p warn([])
p warn("")
p warn(category: :deprecated)
p warn("dep", category: :deprecated)
Warning[:deprecated] = true
p warn("dep", category: :deprecated)
p warn("exp", category: :experimental)
p warn("n", category: nil)
p warn("s", category: "deprecated")
def f = warn("up0", uplevel: 0)
def g = warn("up1", uplevel: 1)
f
g
warn("up", uplevel: 100)
warn("fl", uplevel: 0.5)
[1].each { warn("blk", uplevel: 0) }
def t
  yield
rescue Exception => e
  p e
end
t { warn("x", uplevel: -1) }
t { warn("x", uplevel: "a") }
t { warn("x", category: :foo) }
t { warn("x", category: 1) }
t { warn("x", nope: 1) }
Kernel.warn("kw")
$VERBOSE = nil
p warn("silent")
$VERBOSE = false
warn("multi\nline", uplevel: 0)
warn("a", "b", uplevel: 0)
class Foo; def t = warn("in foo"); end
Foo.new.t
t { Foo.new.warn("a") }
def Warning.warn(msg)
  print "W1 #{msg}"
end
warn("old")
warn("old", category: :experimental)
warn("old", category: :deprecated)
