# except / select / ... of a Hash whose key was changed after it was put; the calls of `hash`
def t = (yield rescue [$!.class, $!.message])
a = [1]
h = {a => 1, [2] => 2, c: 3}
a[0] = 2
p h.size, h.except(:c), h.except(:c).size, h.except.size
$n = 0
class K; def hash = ($n += 1; 1); def eql?(o) = equal?(o); end
h = {K.new => 1, K.new => 2}
$n = 0
h.except(:zz); p $n
class R; def hash = ($r ? raise("hash called") : 1); end
h = {R.new => 1, a: 2}
$r = true
p t { h.except(:a).size }
