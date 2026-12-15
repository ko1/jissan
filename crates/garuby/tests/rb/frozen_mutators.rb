# Every mutator of Array / Hash / String raises FrozenError on a frozen receiver (before a block runs).
def try(label)
  r = yield
  puts "#{label}: ok #{r.inspect}"
rescue => e
  puts "#{label}: #{e.class}: #{e.message}"
end

A = [3, 1, 2].freeze
[
  [:<<, 4], [:push, 4], [:append, 4], [:pop], [:shift], [:unshift, 0], [:prepend, 0], [:insert, 1, 9],
  [:concat, [4]], [:[]=, 0, 9], [:[]=, 0, 2, 9], [:clear], [:replace, [1]], [:delete, 1], [:delete_at, 0],
  [:reverse!], [:compact!], [:sort!], [:fill, 0], [:uniq!], [:slice!, 0], [:rotate!], [:flatten!],
  [:map!], [:collect!], [:pop, 1], [:shift, 1],
].each { |m, *args| try("Array##{m}") { A.dup.freeze.__send__(m, *args) { |x| p [:yielded, x]; x } } }
[:delete_if, :reject!, :keep_if, :select!, :sort_by!].each { |m| try("Array##{m}") { A.__send__(m) { |x| p [:yielded, x]; true } } }
try("Array#map! no block") { A.map!.class }
p A
a = [1, 2]
a << 3
a[5] = 6
p a, a.frozen?
a.freeze
try("a[0]=") { a[0] = 1 }
try("a <<") { a << 1 }
p a

H = {a: 1, b: 2}.freeze
[
  [:[]=, :c, 3], [:store, :c, 3], [:delete, :a], [:shift], [:clear], [:replace, {}], [:update, {c: 3}],
  [:merge!, {c: 3}], [:default=, 0], [:compare_by_identity], [:rehash],
].each { |m, *args| try("Hash##{m}") { H.__send__(m, *args) } }
[:delete_if, :reject!, :keep_if, :select!, :transform_values!, :transform_keys!].each { |m| try("Hash##{m}") { H.__send__(m) { |*x| p [:yielded, x]; true } } }
p H
h = {}
h[:x] = 1
h.freeze
try("h[:y]=") { h[:y] = 2 }
p h, h.frozen?

S = "abc".freeze
[
  [:<<, "d"], [:concat, "d"], [:replace, "x"], [:clear], [:insert, 0, "x"], [:prepend, "x"], [:[]=, 0, "x"],
  [:slice!, 0], [:setbyte, 0, 65], [:succ!], [:next!], [:chomp!], [:chop!], [:strip!], [:lstrip!], [:rstrip!],
  [:upcase!], [:downcase!], [:capitalize!], [:swapcase!], [:sub!, "a", "b"], [:gsub!, "a", "b"],
  [:delete_prefix!, "z"], [:delete_suffix!, "z"],
].each { |m, *args| try("String##{m}") { S.__send__(m, *args) } }
p S
s = +"xy"
s << "z"
p s, s.frozen?
s.freeze
try("s <<") { s << "w" }
p s
