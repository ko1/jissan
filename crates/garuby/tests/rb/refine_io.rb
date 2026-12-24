# What a review of the refinements found (2026-12-24).
module R; refine(Integer) { def z = 1 }; end
using R
2.times { $stdout.puts 1 }
$stdout.print("a\n"); $stdout.print("b\n"); $stdout.write("c\n") if $stdout.respond_to?(:write)
p $stdout.respond_to?(:puts), ($stdout.nope rescue $!.class), ($stdout.nope rescue $!.class)
2.times { p Time.at(0).utc.year, Dir.respond_to?(:pwd) }
def t(x) = raise("e")
class S; def to_s = raise("ts"); end
def bt = (yield; 0) rescue $!.backtrace.map { |l| l[/\d+:in .*/] }
p bt { "#{S.new}" }, bt { S.new.send(:to_s) }, bt { S.new.public_send(:to_s) }
def cl = caller_locations(1, 1)[0].label
p send(:cl), cl, "#{cl}"
p "#{:a}#{1}"
module Rs; refine(Symbol) { def to_s = "Y" }; refine(Integer) { def to_s = "I" }; end
using Rs
p "#{:a}#{1}"
