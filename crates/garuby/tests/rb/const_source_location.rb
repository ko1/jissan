X = 1
module M
  Y = 2
  class K; end
end
class C
  include M
  Z = 3
end
X = 5
p(Object.const_source_location(:X).then { |l| l && l.empty? ? l : l && [File.basename(l[0]), l[1]] })
p(M.const_source_location(:Y).then { |l| l && l.empty? ? l : l && [File.basename(l[0]), l[1]] })
p(M.const_source_location("K").then { |l| l && l.empty? ? l : l && [File.basename(l[0]), l[1]] })
p(Object.const_source_location("M::Y").then { |l| l && l.empty? ? l : l && [File.basename(l[0]), l[1]] })
p(Object.const_source_location("::M::K").then { |l| l && l.empty? ? l : l && [File.basename(l[0]), l[1]] })
p(C.const_source_location(:Y).then { |l| l && l.empty? ? l : l && [File.basename(l[0]), l[1]] })
p(C.const_source_location(:Y, false).then { |l| l && l.empty? ? l : l && [File.basename(l[0]), l[1]] })
p(C.const_source_location(:Z).then { |l| l && l.empty? ? l : l && [File.basename(l[0]), l[1]] })
p(M.const_source_location(:X).then { |l| l && l.empty? ? l : l && [File.basename(l[0]), l[1]] })
p(Object.const_source_location(:String).then { |l| l && l.empty? ? l : l && [File.basename(l[0]), l[1]] })
p(Object.const_source_location(:Nope).then { |l| l && l.empty? ? l : l && [File.basename(l[0]), l[1]] })
p(Object.const_source_location(:M).then { |l| l && l.empty? ? l : l && [File.basename(l[0]), l[1]] })
begin
  Object.const_source_location("x")
rescue NameError => e
  p e.class, e.message
end
begin
  Object.const_source_location("X::Y")
rescue TypeError => e
  p e.class, e.message
end
