p :abc.match?(/b/), :abc.match?(/z/), :abc.match(/b/)
p :abc =~ /c/
p :abc.match?("b")
p Regexp.escape(:"a.b")
p Regexp.quote(:x)
p Regexp.escape("a b")
