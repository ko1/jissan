# (re-1) A signal in a long match: the handler runs, matches, collects; the match goes on with what it began.
hits = 0
s = nil
trap(:USR1) do
  hits += 1
  s = "other " * 9
  GC.start
  "x" * 100 =~ /x+/
end
re = /^(a*)*\1?$/
from = ->(delay) { `(sleep #{delay}; kill -USR1 #{$$}) > /dev/null 2>&1 &` }
3.times do |i|
  before = hits
  from[0.05]
  n = 14
  while hits == before
    s = "a" * n + "b"
    text = s.dup
    r = case i
        when 0 then re.match?(s)
        when 1 then s =~ re
        else s.sub(re, "").size == n + 1
        end
    n += 1 if n < 24
  end
  p r
end
p hits
from[0.05]
begin
  trap(:USR1) { raise "out" }
  n = 14
  loop { re.match?("a" * n + "b"); n += 1 if n < 24 }
rescue => e
  p e.message
end
begin
  Regexp.new("^(a*)*\\1?$", timeout: 0.05).match?("a" * 40 + "b")
rescue Regexp::TimeoutError => e
  p e.message
end
# A match that never fails on its way stops between two steps, not at a failure: it must go on from there.
trap(:USR1) { hits += 1; GC.start }
long = "ab," * 100_000
[/\A(?:\w+,)*\z/, /\A(?:ab,|c)*\z/, /\A(?:(?=\w*,)\w*,){3,}\z/].each do |r|
  before = hits
  from[0.02]
  all = []
  all << (long =~ r) while hits == before
  p all.uniq
end
