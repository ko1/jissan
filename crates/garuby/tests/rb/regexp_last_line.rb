# `if /re/` is `/re/ =~ $_`: in if, unless, `!`, not, and / or, ?:, with an interpolation and with /o.
def f(line, x)
  $_ = line
  r = []
  r << (if /a/ then $~.pre_match end) << (1 if /b/) << (2 unless /b/)
  r << (!/#{x}/) << (/z/ ? 1 : 2) << (not /a/) << (/q/ || /(y)/ and $1) << (/#{x}/o ? 3 : 4)
  r
end
p f("xay", "y"), f("b", "q"), f("", "")
$_ = nil
p((1 if /a/), $~)
p((1 if (/a/ and /b/)))
$_ = 3
begin
  1 if /a/
rescue => e
  p e
end
i = 0
while i < 200
  $_ = "l#{i}"
  $n = i if /(\d)7$/
  i += 1
end
p $n, $1
# a Regexp's =~ redefined is called
class Regexp
  alias old =~
  def =~(o) = [:mine, o]
end
$_ = "zz"
p((/a/ ? 1 : 2))
