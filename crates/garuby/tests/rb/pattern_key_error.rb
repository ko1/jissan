# NoMatchingPatternKeyError#key / #matchee raise ArgumentError unless they were given.
e = NoMatchingPatternKeyError.new("m")
p((e.key rescue $!), (e.matchee rescue $!))
e = NoMatchingPatternKeyError.new("m", key: nil, matchee: nil)
p e.key, e.matchee
e = NoMatchingPatternKeyError.new(key: 1)
p e.key, (e.matchee rescue $!), e.message
begin
  { a: 1 } => { b: }
rescue NoMatchingPatternKeyError => x
  p x.key, x.matchee
end
