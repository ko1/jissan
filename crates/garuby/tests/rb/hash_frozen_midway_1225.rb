# A Hash that is frozen in the middle: by the block, by `hash`, by `eql?`.  What was changed before stays, then FrozenError.
# actual: `z.delete_if { z.freeze; true }` went on to {}, expected: FrozenError
class F
  attr_accessor :h, :n
  def initialize(n, h = nil, at = :hash) = (@n, @h, @at = n, h, at)
  def hash = (@h&.freeze if @at == :hash; 7)
  def eql?(o) = (@h&.freeze if @at == :eql; o.n == @n)
  def inspect = "F#{@n}"
end
def t(n)
  r = begin; yield; rescue Exception => e; [e.class, e.message[0, 60]]; end
  puts "#{n}: #{r.inspect[0, 150]}"
end
mk = -> { {a: 1, F.new(1) => 2, c: 3, "s" => nil} }
%i[hash eql].each do |at|
  [1, 9].each do |k|
    t([at, k, :aset]) { h = mk.(); r = (h[F.new(k, h, at)] = 5 rescue $!.class); [r, h.size, h] }
    t([at, k, :store]) { h = mk.(); r = (h.store(F.new(k, h, at), 5) rescue $!.class); [r, h.size, h] }
    t([at, k, :delete]) { h = mk.(); r = (h.delete(F.new(k, h, at)) rescue $!.class); [r, h.size, h] }
    t([at, k, :update]) { h = mk.(); r = (h.update({F.new(k, h, at) => 1, z: 1}) rescue $!.class); [r.class, h.size] }
    t([at, k, :updateb]) { h = mk.(); r = (h.update({F.new(k, h, at) => 1, z: 1}) { 9 } rescue $!.class); [r.class, h.size] }
    t([at, k, :setadd]) { require "set"; s = Set[F.new(1), 2]; r = (s.add(F.new(k, s, at)) rescue $!.class); [r.class, s.size] }
    t([at, k, :setdel]) { s = Set[F.new(1), 2]; r = (s.delete(F.new(k, s, at)) rescue $!.class); [r.class, s.size] }
  end
end
%i[delete_if reject! select! filter! keep_if transform_values! transform_keys! each each_value each_key compact! any? count map].each do |m|
  [true, false].each do |res|
    [0, 1, 3].each do |w|
      t([m, res, w]) { h = mk.(); i = -1; r = (h.send(m) { |*x| h.freeze if (i += 1) == w; res } rescue $!.class); [r.class, h.size, h, i] }
    end
  end
end
%i[update merge!].each { |m| t(m) { h = {a: 1, b: 2, c: 3}; r = (h.send(m, {a: 5, b: 6, d: 7}) { |k, *| h.freeze if k == :a; 0 } rescue $!.class); [r, h] } }
%i[default_proc fetch].each { |m| t(m) { h = Hash.new { |x, k| x.freeze; x[k] = 1 }; h[:q] } }
t(:fe) { h = {a: 1}; h.each { |k, v| h.freeze; h.delete(k) }; h }
t(:rehash) { h = {}; k = F.new(1); h[k] = 1; k.h = h; r = (h.rehash rescue $!.class); [r.class, h.size] }
t(:cbi) { h = {a: 1}; h.each { h.compare_by_identity } }
%i[select! reject! delete_if keep_if filter! map! collect! add? merge subtract].each { |m| t([:set, m]) { s = Set[1, 2, 3]; a = %i[merge subtract].include?(m) ? [[7, 8]] : m == :add? ? [8] : []; r = (s.send(m, *a) { s.freeze; true } rescue $!.class); [r.class, s.size, s.to_a] } }
t(:tk) { [{a: 1, b: 2, c: 3}.transform_keys!({a: :b}), {a: 1, b: 2, c: 3}.transform_keys!({a: :b, b: :a}), {a: 1, b: 2}.transform_keys!({a: :z}) { |k| :"#{k}q" }, {1=>:a,2=>:b,3=>:c}.transform_keys!(&:succ)] }
t(:tkh) { h = {a: 1, b: 2, c: 3}; l = []; h.transform_keys! { |k| l << h.dup; k.to_s }; [h, l] }
t(:tkn) { {a: 1}.transform_keys!(nil) }
t(:tkh2) { o = Object.new; def o.to_hash = {a: 5}; {a: 1}.transform_keys!(o) }
t(:tkd) { m = Hash.new(9); {a: 1}.transform_keys!(m) }
t(:tkc) { c = Class.new(Hash) { define_method(:[]=) { |k, v| raise "x" }; def delete(k) = raise("y") }; h = c.new; h.store(:a, 1); h.transform_keys!(&:to_s) }
t(:tkr) { h = {a: 1, b: 2}; begin; h.transform_keys! { |k| raise "q" if k == :b; :z }; rescue; end; h }
t(:tkb) { h = {a: 1, b: 2, c: 3}; h.transform_keys! { |k| break 7 if k == :b; k.to_s }; h }
t(:tki) { h = {a: 1}; h.each { h.transform_keys!(&:to_s) } }
t(:tke) { [{a: 1}.transform_keys!.size, {}.transform_keys! { 1 }, {a: 1}.freeze.transform_keys!({})] }
class I
  def initialize(n) = @n = n
  def hash = ($c += 1; @n)
  def eql?(o) = true
  def inspect = ($h2.shift; "I#{@n}")
end
$c = 0
p [{}[I.new(1)], {}.key?(I.new(1)), {}.delete(I.new(1)), {}.fetch(I.new(1), 2), $c]
$h2 = {I.new(1) => :one, I.new(2) => :two, 3 => [4]}
puts $h2.inspect
p $h2
