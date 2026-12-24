$LOAD_PATH.unshift ARGV[0]; require "share"; S = ShareT
def t(l) = ($stdout.write("#{l}: #{(begin; yield; rescue Exception => e; "raised #{e.class}: #{e.message}"; end).inspect}\n"); $stdout.flush)
class Box; attr_accessor :v; def initialize(v) = @v = v; end
St = Struct.new(:a, :b)
t("an Array") { a = [+"x", [+"y"]]; S.share(a).equal?(a) && [a.frozen?, a[0].frozen?, a[1].frozen?, a[1][0].frozen?] }
t("a Hash's keys and values") { k = Box.new(+"k"); h = { k => [+"v"] }; S.share(h); [h.frozen?, k.frozen?, k.v.frozen?, h[k].frozen?, h[k][0].frozen?] }
t("in what is frozen already") { a = [+"x", { a: +"y" }].freeze; S.share(a); [a[0].frozen?, a[1].frozen?, a[1][:a].frozen?] }
t("instance variables") { b = Box.new([+"x"]).freeze; S.share(b); [b.v.frozen?, b.v[0].frozen?] }
t("a Struct") { s = St.new(+"x", [+"y"]); S.share(s); [s.frozen?, s.a.frozen?, s.b[0].frozen?] }
t("one that holds itself") { a = [+"x"]; a << a; b = Box.new(a); a << b; S.share(a); [a.frozen?, a[0].frozen?, b.frozen?] }
t("many") { a = Array.new(3000) { |i| ["#{i}", { "k#{i}" => +"v" }] }; S.share(a); [a.all? { _1.frozen? && _1[0].frozen? && _1[1].frozen? }, a.flat_map { _1[1].values }.all?(&:frozen?)] }
t("immediates and classes") { [S.share(1), S.share(:a), S.share(nil), S.share(Box).frozen?] }
t("$stdout for reading") { S.readable($stdout) } # (run.sh writes to a file: opened for writing only)
t("$stdout for writing") { S.writable($stdout) }
