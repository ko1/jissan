# frozen_string_literal: true
# dup / clone, string literals under the magic comment, Hash string keys, Module freeze, Struct / Data
def try(label)
  r = yield
  puts "#{label}: ok #{r.inspect}"
rescue => e
  puts "#{label}: #{e.class}: #{e.message}"
end

class Pt
  attr_accessor :x
  def initialize(x) = @x = x
  def inspect = "#<Pt #{@x}>"
end
o = Pt.new(1).freeze
p [o.dup.frozen?, o.clone.frozen?, o.clone(freeze: false).frozen?, o.clone(freeze: true).frozen?]
p [Pt.new(2).clone.frozen?, Pt.new(2).clone(freeze: true).frozen?]
d = o.dup
d.x = 5
p d.x
p [[1].freeze.dup.frozen?, [1].freeze.clone.frozen?, {a: 1}.freeze.dup.frozen?, {a: 1}.freeze.clone.frozen?]
p ["s".dup.frozen?, "s".frozen?, "a#{1}b".frozen?, (+"s").frozen?, (-"s").frozen?]
s = +"abc"
p [s.freeze.equal?(s), s.frozen?, s.dup.frozen?, s.clone.frozen?, (-s).frozen?]
try("literal <<") { "lit" << "x" }
try("interp <<") { "a#{2}" << "x" }

h = {}
k = +"key"
h[k] = 1
p [h.keys[0].frozen?, h.keys[0].equal?(k), k.frozen?]
sk = "fz"
h[sk] = 2
p h.keys[1].equal?(sk)
hi = {}.compare_by_identity
k2 = +"id"
hi[k2] = 1
p [hi.keys[0].frozen?, hi.keys[0].equal?(k2)]

module M; end
M.freeze
p M.frozen?
try("def in frozen module") { module M; def m; end; end }
try("const in frozen module") { M.const_set(:X, 1) }
try("define_method") { M.define_method(:z) {} }
try("ivar on frozen module") { M.instance_variable_set(:@v, 1) }
class K; end
K.freeze
try("reopen and def") { class K; def x; end; end }
try("singleton def") { def K.y; end }
p K.new.frozen?

S = Struct.new(:a, :b)
st = S.new(1, 2).freeze
try("struct setter") { st.a = 3 }
try("struct []=") { st[:b] = 3 }
p st
D = Data.define(:q)
dd = D.new(q: 1)
p dd.frozen?
try("data ivar") { dd.instance_variable_set(:@q, 2) }
p [(1..2).frozen?, (1..).frozen?, 1.0.frozen?, 10r.frozen?, 1i.frozen?, nil.to_a.frozen?]
p ENV.frozen?
try("ENV.freeze") { ENV.freeze }
