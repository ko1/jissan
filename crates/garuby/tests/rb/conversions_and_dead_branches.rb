# zip's arguments, flatten's level, Random's Float seeds, frozen Ranges, Struct#filter; a yield in a branch never taken.
class T2; def to_ary = 5; end
p((Array.try_convert(T2.new) rescue $!.message), ([1].zip(T2.new) rescue $!.message))
class R < Range; end
p R.new(1, 2).frozen?, R.new(1,2).dup.frozen?, (1..2).frozen?, Range.new(1,2).frozen?
p((Random.new(-Float::INFINITY) rescue $!), (srand(Float::NAN) rescue $!), (Random.rand(Float::NAN) rescue $!), (rand(Float::INFINITY) rescue $!), (Random.new.rand(Float::NAN) rescue $!), (Random.bytes(-Float::INFINITY) rescue $!))
p(([1].flatten(2**40) rescue $!), ([1].flatten(-2**40) rescue $!), ([1].flatten(2.0**40) rescue $!), ([1].flatten(2**70) rescue $!), ([1].flatten(Float::NAN) rescue $!), ([1].flatten!(2**40) rescue $!))
a = [1, 2]; class Ec; def initialize(l) = @l = l; def each; @l << :e; yield 1; @l << :f; yield 2; @l << :g; yield 3; end; def respond_to?(m, p = false) = (@l << m; super); end
l = []; p a.zip(Ec.new(l)), l; l = []; p a.each_entry.zip(Ec.new(l)), l rescue p $!
l = []; p({a: 1}.zip(Ec.new(l)), l); l = []; p [].zip(Ec.new(l), nil), l; p(({}.zip(nil) rescue $!), ([].each_entry.zip(nil) rescue $!))
p [1,2,3].zip(Enumerator.new { |y| y << 1; y.yield 2, 3 }), [1,2].zip({a: 1, b: 2}), [1,2].zip(1..)
S = Struct.new(:a, :b); s = S.new(1, 2); p s.filter, s.select, s.select { |v| s.b = 9; true }
["yield if false; 1", "1 ? 2 : yield", "while false; yield; end; 3", "false && yield; 4", "true or yield", "unless true; yield; end; 5", "nil ? yield : 6", "return 1; yield", "if false; [1].each { yield }; end; 7", "if false; class Fo; yield; end; end; 8", "if (false); yield; end; 9", "if false && x; yield; end; 10", "if nil; yield; end; 11", "if :a; 12; else; yield; end", "if 'a'; 13; else; yield; end", "until true; yield; end; 14", "if false; 1; elsif false; yield; end; 15", "if self; 1; else; yield; end", "if !true; yield; end; 16", "defined?(yield); 17", "begin; 1; end while (false && yield)", "[(yield if false)]", "if not false; 18; else yield; end", "if [1]; 1; else; yield; end", "false if yield", "if (1; false); yield; end; 19", "if true || yield; 20; end", "case 1; when 2; yield; end", "->{ yield if false }; 21"].each { |s| r = begin; eval(s); rescue SyntaxError => e; e.message.lines.last; end; puts "#{s} => #{r.inspect}".gsub(%r{/\S*/(?=conversions_)}, "") }
p [2**70, {a: 1}, 1r].intersect?([1r]), [2**70].intersect?([2**70]), (1..40).to_a.intersect?((40..80).to_a), [1].intersect?([1.0])
p (1..3).include?(1..2), (1..3).cover?(1..2), (1..8).zip((1..3).cycle)
$stdout.putc("ab"); $stdout.putc(10); p $stdout.putc("\n")
x = Float::NAN; p [x, 1].intersect?([x]), [Float::NAN].intersect?([0.0 / 0.0 * 1])
