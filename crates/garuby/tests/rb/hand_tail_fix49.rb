# fix-49: small differences found by comparing t/hand stdout with CRuby master
require "delegate"
require "set"
# Hash#sum with a block is the compensated Float sum
p({a: 0.1, b: 0.2, c: 0.3}.sum { _2 })
p({a: 0.1, b: 0.2, c: 0.3}.sum { |k, v| v })
# Regexp.new with String options
p Regexp.new("a", "mix"), Regexp.new("a", ""), (Regexp.new("a", "q") rescue $!)
# Array#- compares Regexps by source and flags
p [/a/, /b/] - [/a/], [/a/i] - [/a/]
# Exception#== converts another class's object with #exception
e = RuntimeError.new("boom")
duck = Object.new; duck.define_singleton_method(:exception) { |*| e }
bad = Object.new; def bad.exception = raise("no")
p e == duck, e == SimpleDelegator.new(e), e == RuntimeError.new("x"), e == 1, e == bad
# with_index without an argument is inspected without one
p [1].each.with_index.inspect, [1].each.with_index(2).inspect, [1].each.with_index(nil).to_a
# Range#include? with String ends
p ("a".."z").include?("bb"), ("a".."zz").include?("bb"), ("A".."z").include?("_"), ("a"..."c").include?("c")
p (("a"..nil).include?("c") rescue $!), ((nil.."e").include?("c") rescue $!)
# Set#delete? on a frozen Set raises even when the element is absent
p((Set[1, 2].freeze.delete?(9) rescue $!.class))
# Complex ** negative Integer with exact parts is made of Rationals
p Complex(2, 0) ** -1, Complex(-2, 0) ** -3, Complex(0, 2) ** -1, Complex(2, 1) ** -1
