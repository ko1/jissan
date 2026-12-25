# Keys that are equal but not the same object, of every built-in class that has a `hash` and an `eql?` of its own:
# they are asked, wherever they are written (Ruby, Rust, C).
# actual: {pr => 1}[pr.dup] was nil, expected: 1
require "set"
require "pathname"
Pt = Struct.new(:x)
Da = Data.define(:x)
class Ti < Time; end
class Ra < Range; end
class Rh < Range; def hash = super; def eql?(o) = super; end
class Pr < Proc; end
module Ident; def hash = 1; def eql?(o) = true; end
class Inc; include Ident; end
class Ali; attr_reader :n; def initialize(n) = @n = n; def same(o) = Ali === o && n == o.n; def h = 1; alias eql? same; alias hash h; end
class Al2; alias hash object_id; end
pr = proc { 1 }
sy = Object.new
m = 5.method(:+)
kinds = {
  proc: [pr, pr.dup], lambda: [l = -> { }, l.clone], method: [m, 5.method(:+)], unbound: [Integer.instance_method(:+), m.unbind],
  time: [Time.at(5), Time.at(5)], time_utc: [Time.at(5).utc, Time.at(5)], time_nsec: [Time.at(5, 1), Time.at(5, 2)], time_sub: [Ti.at(5), Ti.at(5)],
  rational: [Rational(1, 3), Rational(2, 6)], complex: [Complex(1, 2), Complex(1, 2)], complex_f: [Complex(1, 2), Complex(1.0, 2)],
  float: [1.5, 3.0 / 2], big: [2**70, 2**70], int_float: [1, 1.0], string: ["ab", "a" + "b"], regexp: [/a/i, Regexp.new("a", true)],
  match: ["ab".match(/b/), "ab".match(/b/)], range: [1..2, Range.new(1, 2)], range_ex: [1..2, 1...2], range_sub: [Ra.new(1, 2), Ra.new(1, 2)], range_mix: [Ra.new(1, 2), 1..2], range_super: [Rh.new(1, 2), Rh.new(1, 2)], range_time: [Time.at(1)..Time.at(2), Time.at(1)..Time.at(2)], range_nest: [[Ra.new(1, 2)], [Ra.new(1, 2)]], struct: [Pt.new(1), Pt.new(1)], data: [Da.new(x: 1), Da.new(x: 1)],
  set: [Set[1, 2], Set[2, 1]], pathname: [Pathname("a"), Pathname("a")], array: [[1, [2]], [1, [2]]], hash: [{a: 1}, {a: 1}],
  nested: [[Time.at(5), pr], [Time.at(5), pr.dup]], module: [Inc.new, Inc.new], aliased: [Ali.new(1), Ali.new(1)], aliased_not: [Ali.new(1), Ali.new(2)], by_id: [Al2.new, Al2.new],
  object: [Object.new, Object.new], exception: [RuntimeError.new("a"), RuntimeError.new("a")], klass: [String, String], enumerator: [[1].each, [1].each],
  encoding: [Encoding::UTF_8, "a".encoding], random: [Random.new(1), Random.new(1)], step: [1.step(5, 2), 1.step(5, 2)], stat: [File.stat("/"), File.stat("/")], singleton: [def sy.hash = 1, 1],
}
kinds.each do |k, (a, b)|
  h = {a => 1}
  p [k, h[b], a.eql?(b), a.hash == b.hash, [a, b].uniq.size, ([a] & [b]).size, ([a] - [b]).size, {a => 1, b => 2}.size, Set[a, b].size, h.dup.delete(b), h == {b => 1}, [a, b].group_by(&:itself).size]
rescue NoMethodError, NotImplementedError => e
  p [k, e.class]
end
# every kind against every other one: what is `eql?`  (but `module`, eql? to everything: CRuby asks it when one byte of the
# hashes is the same, and that of a String is another each time)
all = kinds.except(:module).map { |k, v| [k, v[0]] }
all.each { |k, a| p [k, all.select { |_, b| a.eql?(b) }.map(&:first), all.count { |_, b| {a => 1}.key?(b) }] }
