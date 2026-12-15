# Set / Rational / Complex / Symbol#name and frozen state
def try(label)
  r = yield
  puts "#{label}: ok #{r.inspect}"
rescue => e
  puts "#{label}: #{e.class}: #{e.message}"
end

s = Set[1, 2]
p s.frozen?
s.freeze
p s.frozen?
try("Set#add") { s.add(3) }
try("Set#delete") { s.delete(1) }
p s.include?(1), s.size
p [s.dup.frozen?, s.clone.frozen?, s.clone(freeze: false).frozen?]
d = s.dup
d << 9
p d.size
e = Set.new.freeze
p e.empty?, e.include?(1)
p [3r.frozen?, Complex(1, 2).frozen?, :abc.name.frozen?, :abc.name]
try("Symbol#name <<") { :abc.name << "x" }
p [1, 2].freeze.map { |x| x * 2 }.frozen?
p "abc".freeze.upcase.frozen?
h = {"k" => 1}
p h.keys[0].frozen?
