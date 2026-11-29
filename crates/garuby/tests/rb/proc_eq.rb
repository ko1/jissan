pr = proc {}
p pr == pr, pr.eql?(pr), pr == proc {}, pr == 1
d = pr.dup
p d == pr, pr == d, d.eql?(pr), d.equal?(pr), d.hash == pr.hash, pr.hash == proc {}.hash
l = lambda {}
p l == l.dup, l.dup.lambda?, l == proc {}
def cap(&b) = b
def m(&b) = [proc(&b), cap(&b)]
x = m { 1 }
p x[0] == x[1], x[0].equal?(x[1])
b = [1, 2].map { |i| cap { i } }
p b[0] == b[1]
y = :upcase.to_proc
p y == :upcase.to_proc, y == :downcase.to_proc
p pr.clone == pr
