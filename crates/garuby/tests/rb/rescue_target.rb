# `rescue => x` where x is not a local variable
class Holder; attr_accessor :err; end
class Box; def []=(i, v); (@h ||= {})[i] = v; end; def [](i); @h[i]; end; end
class K; def initialize; begin; raise "iv"; rescue => @e; end; end; def e = @e; end
p K.new.e.message
begin; raise "gv"; rescue => $g; end
p $g.message
h = Holder.new
begin; raise "attr"; rescue => h.err; end
p h.err.message
b = Box.new
begin; raise "idx"; rescue => b[3]; end
p b[3].message
a = [nil, nil]
begin; raise "arr"; rescue => a[1]; end
p a[1].message
module M; end
begin; raise "const"; rescue => M::E; end
p M::E.message
begin; raise "cv"; rescue => X; end
p X.message
class CV; def go; begin; raise "cvar"; rescue => @@c; end; @@c; end; end
p CV.new.go.message
# the receiver is not evaluated if the clause does not match
def side; puts "side"; Holder.new; end
begin
  begin; raise "x"; rescue ArgumentError => side.err; end
rescue => e
  p e.message
end
begin; raise TypeError, "t"; rescue ArgumentError, TypeError => h.err; end
p h.err.class
