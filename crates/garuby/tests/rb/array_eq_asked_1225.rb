# Which `==` is asked, of whom, in what order and how often, by the methods of Array that look for an element (load-1, 2026-12-25).
$log = []
class EqObj
  attr_reader :n
  def initialize(n, v) = (@n, @v = n, v)
  def ==(o) = ($log << "#{@n}==#{o.is_a?(EqObj) ? o.n : o.inspect}"; @v)
  def eql?(o) = ($log << "#{@n}.eql?"; super)
  def hash = ($log << "#{@n}.hash"; @n.hash)
  def inspect = @n
end
T, F, N, W = EqObj.new("T", true), EqObj.new("F", false), EqObj.new("N", nil), EqObj.new("W", 1)
ARYS = [[1], [1, 1], [1, 2, 1, 2], [1.5], ["a"], [:a], [nil], [true], [2**70], [2r], [1i], [[1]], [1..2], [Object], [T], [F, 1], [1, F, 2.5, "s", nil, 2**70]]
OPS = {
  "index" => ->(a, o) { a.index(o) }, "rindex" => ->(a, o) { a.rindex(o) }, "include?" => ->(a, o) { a.include?(o) },
  "member?" => ->(a, o) { a.member?(o) }, "count" => ->(a, o) { a.count(o) }, "delete" => ->(a, o) { a.dup.delete(o) }, "-" => ->(a, o) { a - [o] }, "difference" => ->(a, o) { a.difference([o]) },
  "&" => ->(a, o) { a & [o] }, "intersect?" => ->(a, o) { a.intersect?([o]) }, 
  
  "==" => ->(a, o) { a == [o] }, "== of o" => ->(a, o) { [o] == a }, "eql?" => ->(a, o) { a.eql?([o]) }, "=== o" => ->(a, o) { a.any?(o) }, "none? o" => ->(a, o) { a.none?(o) },
  "e == o" => ->(a, o) { a[0] == o }, "e != o" => ->(a, o) { a[0] != o }, "e === o" => ->(a, o) { a[0] === o }, "e.equal" => ->(a, o) { a[0].equal?(o) },
  "Enumerable#include?" => ->(a, o) { a.each_entry.include?(o) }, "each.count" => ->(a, o) { a.each.count(o) }, 
  
  "Hash ==" => ->(a, o) { { 1 => a[0] } == { 1 => o } },
  "Struct ==" => ->(a, o) { S.new(a[0]) == S.new(o) }, "Range ==" => ->(a, o) { (a[0]..nil rescue return :bad) == (nil..nil) }, "case" => ->(a, o) { case o when a[0] then 1 else 2 end }, "delete_if" => ->(a, o) { a.dup.delete_if { |x| x == o }.size },
}
S = Struct.new(:x)
OPS.each do |name, f|
  ARYS.each do |a|
    [T, F, N, W].each do |o|
      $log.clear
      r = begin
        f.(a, o)
      rescue => e
        e.class
      end
      puts "#{name} #{a.inspect} #{o.n}: #{r.inspect} [#{$log.join(" ")}]"
    end
  end
end
