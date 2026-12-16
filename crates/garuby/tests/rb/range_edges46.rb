def t; yield; rescue Exception => e; puts "#{e.class}: #{e.message[0, 80]}"; end
t { p (1..3r), (1r..3), (1r..3r).include?(2), (1..3r).cover?(2.5), (1r..3r) === 2 }
t { p 1 <=> 3r, 3r <=> 1 }
o = Object.new
def o.to_int = 2
s = +"hello world"
p s[o..], s[..o], s[...o], s.slice(o..)
t { u = s.dup; u[..o] = "X"; p u }
t { p ((2**62 - 3)..(2**62)).to_a.size, ((2**62 - 1)..).first(3), 1.step(2**62, 2**61).to_a }
t { p (..-2**62).last(2), (..2**64).last(2), (...5).last(2), (..5).last(0) }
t { p (0.0..2**62).step(2**61).to_a, 1.0.step(2**62, 2**61).size, 1.step(2**63, 2**62).size }
t { p [0] * 2**61 }
t { p [] * 2**61 }
t { [0][2**62 - 1] = 2 }
t { [0][(2**62 - 1)..] = 2 }
t { p (2**61).object_id, (2**62 - 1).object_id }
class TA; def to_ary = [1, 2]; end
p("%d-%d" % TA.new)
