# Range#=== / cover? / include? ask Integer#<=> (a redefined one too); cover? of a Range
def t(n); r = begin; yield; rescue Exception => e; "#{e.class}: #{e.message}"; end; puts "#{n}: #{r.inspect}"; end
t(:cr) { [(2..5).cover?(3..4), (2..5).cover?(1..4), (2..5).cover?(2..5), (2..5).cover?(2...6), (2...5).cover?(2..5), (2..5).cover?(5..2), (2..5).cover?(3...3), (2..).cover?(3..), (2..).cover?(3..9), (..5).cover?(..3), (2..5).cover?(3..), (1..5).cover?(1...5.5), (1..5).cover?(1..5.5), (1.0..5.0).cover?(2..3)] }
t(:cs) { [("a".."z").cover?("c".."d"), ("a".."z").cover?("c"), (2..5).cover?(3), (2..5) === (3..4)] }
def eqq(x) = (2..5) === x
def cs(x) = case x when 2..5 then :y else :n end
300.times { eqq(3); cs(3) }
t(:warm) { [eqq(3), eqq(7), cs(3), cs(9)] }
$log = []
class Integer
  alias_method :orig_cmp, :<=>
  def <=>(o) = ($log << [self, o]; orig_cmp(o))
end
t(:redef) { [eqq(3), cs(3), (2..5).cover?(3), (2..5).include?(3), (2..5).member?(3), (2..5) === 7, (2...5) === 5] }
t(:log) { $log.size }
t(:log_first) { $log.first(4) }
class Integer; def <=>(o) = nil; end
t(:nil) { [eqq(3), cs(3), (2..5).cover?(3)] }
class Integer; def <=>(o) = orig_cmp(o); end
$log.clear
t(:sort) { [[3, 1, 2].sort, [3, 1, 2].max, ["b", "a"].sort] }
class String; alias_method :orig_cmp, :<=>; def <=>(o) = (puts "s<=>"; orig_cmp(o)); end
t(:ssort) { ["b", "a"].sort }
