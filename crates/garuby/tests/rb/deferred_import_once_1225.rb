# A method that import_methods copies before it is first called (its file does not call `using`, so it is deferred):
# `/o`, the state of END and the Regexp literal are one for the original and the copies (CRuby copies the iseq as it is).
require "tmpdir"
dir = Dir.mktmpdir
File.write((f = dir + "/m1.rb"), <<~'R')
  module M1
    def oo(x) = /#{x}/o.source
    def en(x) = (END { puts "end #{x}" }; 1)
    def lit = /q/
  end
  class K; include M1; end
R
load f
File.unlink(f)
Dir.rmdir(dir)
module R1; refine(String) { import_methods M1 }; refine(Symbol) { import_methods M1 }; end
module R2; refine(Integer) { import_methods M1 }; end
using R1
using R2
p ["a".oo(1), K.new.oo(2), :a.oo(3), 1.oo(4), K.new.oo(5)]
"a".en(5); K.new.en(6); :a.en(7); 1.en(8)
p ["a".lit.equal?(K.new.lit), "a".lit.equal?("b".lit), :a.lit.equal?(1.lit)]
