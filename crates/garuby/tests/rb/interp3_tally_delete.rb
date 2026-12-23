def probe_tally(v)
  p [1].tally({1 => v})
rescue TypeError => e
  p [e.class, e.message]
end
probe_tally("a")
probe_tally(nil)
probe_tally(1.5)
probe_tally((2**62) - 1)

a = [1, 2, 1]
p a.delete(1), a
a = [+"a", +"b", +"a"]
last = a.last
p a.delete(+"a").equal?(last), a

class Integer
  def ==(o) = equal?(2)
end
a = [1, 2, 3]
p a.delete(1), a

key = +"x"
el = +"y"
def el.==(o)
  GC.start
  o.eql?("x")
end
a = [el, +"z"]
p a.delete(key).equal?(el), a

class String
  def ==(o) = false
end
a = [+"a", +"b"]
p a.delete(+"a"), a
