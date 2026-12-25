# the same for the others
def t = (yield rescue [$!.class, $!.message])
a = [1]
h = {a => 1, [2] => 2, c: 3}
a[0] = 2
p h.select { true }.size, h.reject { false }.size, h.transform_values { 1 }.size, h.merge({}).size, h.compact.size, h.dup.size, {**h}.size, h.to_h.size, h.filter_map { 1 }.size
e = {z: 1}
p e.update(h).size
p({}.update(h).size)
