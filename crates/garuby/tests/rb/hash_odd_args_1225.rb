# Conversions of the wrong kind, and a receiver that changes in the middle: an error, or what CRuby gives, never the end of
# the process.  actual: h.replace(x), x.to_hash => nil, and [a].eql?([b]), a.eql? shortens the Array, panicked
def t(n) = puts("#{n}: #{(yield rescue "#{$!.class}: #{$!.message}").inspect}")
class C; def initialize(r) = @r = r; def to_hash = Proc === @r ? @r.call : @r; end
[nil, 1, "x", [1], {b: 2}, Hash.new(5).update(c: 3), Hash.new { 6 }].each do |r|
  %i[replace merge update merge! == <= < >= > eql?].each { |m| t("#{r.inspect} #{m}") { h = {a: 1}; [h.__send__(m, C.new(r)), h, h[:no]] } }
  t("#{r.inspect} Hash[]") { Hash[C.new(r)] }
  t("#{r.inspect} tally") { [1].tally(C.new(r)) }
  t("#{r.inspect} transform_keys!") { {a: 1}.transform_keys!(C.new(r)) }
end
%i[replace update].each do |m|
  t("#{m} freezes") { h = {a: 1}; [(h.__send__(m, C.new(-> { h.freeze; {b: 1} })) rescue $!.class), h] }
  t("#{m} raises") { h = {a: 1}; [(h.__send__(m, C.new(-> { raise "no" })) rescue $!.message), h] }
  t("#{m} clears") { h = {a: 1}; h.__send__(m, C.new(-> { h.clear; {b: 1} })) }
  t("#{m} self") { h = {a: 1}; h.__send__(m, C.new(-> { h })) }
  t("#{m} in each") { h = {a: 1}; h.each { h.__send__(m, {z: 1}) } }
end
t("replace, own default") { c = Class.new(Hash) { def default(*) = 9; def default_proc = raise("asked") }; h = {}; h.replace(c.new.update(a: 1)); [h, h[:q]] }
class E
  def initialize(&b) = @b = b
  def eql?(o) = (@b&.call; true)
  def ==(o) = (@b&.call; true)
  def hash = 1
  def <=>(o) = (@b&.call; 0)
end
%i[eql? ==].each do |m|
  %i[clear pop push].each do |c|
    [0, 1].each do |w|
      t("Array #{m} #{c} #{w}") do
        a = [1, 2, 3]
        b = [1, 2, 3]
        e = E.new { x = w == 0 ? a : b; c == :push ? x.push(4) : x.__send__(c) }
        a[1] = e
        b[1] = E.new
        [a.__send__(m, b), a.size, b.size]
      end
    end
  end
end
