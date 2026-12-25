# A variable keeps its object when machine code has the method that gave it in line, and nothing reads the variable.
require "tmpdir"
Dir.mktmpdir do |dir|
  Dir.chdir(dir) do
    $n = 0
    def held?(n) = File.open(n) { |g| g.flock(File::LOCK_SH | File::LOCK_NB) } == false
    def lk = (f = File.open("l#{$n += 1}", "w"); f.flock(File::LOCK_EX); f)
    def n = "l#{$n}"
    def gc = (GC.start; Array.new(50) { |i| i.to_s }; GC.start)
    class File
      def me = self
      def me2(a, b = self) = b
      def me3 = (x = self; x)
    end
    class Carry < StandardError; def initialize(o) = (@o = o; super("c")); end
    class Box; attr_accessor :v; def get = @v; def put(x) = @v = x; end
    def same(x) = x
    def yielded = yield
    def a1 = (l = lk.itself; gc; held?(n))
    def a2 = (l = lk.me; gc; held?(n))
    def a3 = (l = lk.me2(1); gc; held?(n))
    def a4 = (l = lk.me3; gc; held?(n))
    def a5 = (l = same(lk); gc; held?(n))
    def a6 = (l = same(lk.me); gc; held?(n))
    def a7 = (b = Box.new; b.v = lk; l = b.get; b.put(nil); gc; held?(n))
    def a8 = (l = yielded { lk }; gc; held?(n))
    def a9 = (l = nil; 2.times { l = lk.me }; gc; held?(n))
    def b1 = (l = lk.me; l = nil; gc; held?(n) || true)
    def b2(t) = (l = t ? lk.me : lk.itself; gc; held?(n))
    def b3 = (i = 0; r = []; while i < 3; l = lk.me; gc; r << held?(n); i += 1; end; r)
    # the method that has the variable is in line itself (its first ops are, `gc` is on a way taken later), up to three deep
    def n1(x, f) = (l = f.me; x > 30 ? (gc; held?(n)) : true)
    def n2(x, f) = (f2 = f.itself; f = nil; n1(x, same(f2)))
    def n3(x, f) = (a, b = f.me, 1; r = n2(x, a); a = nil; r)
    def n4(x, f) = (y = f.me; f = nil; x > 30 ? gc : 0; yield)
    def n5(x, f = lk) = (x > 30 ? (gc; held?(n)) : true)
    def c1(x) = n1(x, lk)
    def c2(x) = n2(x, lk)
    def c3(x) = n3(x, lk)
    def c4(x) = n4(x, lk) { held?(n) }
    def c5(x) = n5(x)
    def c6(x) = [1].map { |z| n1(x, lk.me) }[0]
    def c7(x) = (r = nil; 2.times { l = same(lk); r = n3(x, l) }; r)
    def c8(x) = (i = 0; r = nil; while i < 3; l = lk.me; r = n2(x, l); i += 1; end; r)
    def c9(x) = [lk.me, gc, held?(n)][2]
    def d1(x) = (begin; raise Carry.new(lk); rescue => e; gc; held?(n); end)
    def d2(x) = lk.me.then { |q| gc; held?(n) }
    %i[c1 c2 c3 c4 c5 c6 c7 c8 c9 d1 d2].each { |m| r = []; 60.times { |x| r << __send__(m, x) }; p [m, r.tally] }
    %i[a1 a2 a3 a4 a5 a6 a7 a8 a9 b1 b3].each { |m| r = []; 40.times { r << __send__(m) }; p [m, r.flatten.tally] }
    r = []; 40.times { |i| r << b2(i.even?) }; p r.tally
    r = []; 40.times { r << a1 }; p r.tally
  end
end
