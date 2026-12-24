class V; include Comparable; attr_reader :n; def initialize(n) = @n = n; def <=>(o) = (Array.new(200) { "x" * 100 }; n <=> o.n); def succ = V.new(n + 1); def to_s = "v#{n}"; end
r = V.new(1)..V.new(9)
300.times { |i| raise "bad" unless r.cover?(V.new(2)..V.new(5)) && !r.cover?(V.new(2)..V.new(20)) && r.cover?(V.new(1)...V.new(9)) }
puts :ok
