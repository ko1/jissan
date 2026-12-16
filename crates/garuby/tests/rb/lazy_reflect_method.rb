m = "abc".method(:partition)
p m.owner
p m.call("b")
