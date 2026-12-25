class Rn; def hash = ($c = $c.to_i + 1); end
h = {Rn.new => 1}
p((h.update(h) rescue [$!.class, $!.message]))
p h.size
