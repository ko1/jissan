# gsub!/sub!/gsub blocks that modify the receiver, and to_str arguments.
s = +"hello world"
begin
  s.gsub!(/o/) { s << "x"; "0" }
rescue => e
  p [e.class, e.message]
end
t = +"abcabc"
begin
  t.gsub(/b/) { t.replace("z"); "1" }
rescue => e
  p [e.class, e.message]
end
u = +"abcabc"
p u.sub(/b/) { u << "z"; "1" }
class P; def to_str; "l"; end; end
class R; def to_str; "L"; end; end
p "hello".sub(P.new, "_")
p "hello".gsub(P.new, R.new)
p "hello".gsub("l", R.new)
begin
  "hello".sub(/l/, 1)
rescue => e
  p [e.class, e.message]
end
begin
  "hello".sub(1, "x")
rescue => e
  p [e.class, e.message]
end
