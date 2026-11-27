# alias $new $old: both names are one variable, from when the statement runs; an alias
# binds to the entry, so making the old name an alias later does not move it.
$b0 = 10
p [:before, $a0]
alias $a0 $b0
p [:after, $a0]
if false
  alias $a1 $b0
end
p $a1
def mk; alias $a2 $b0; end
p $a2
mk
p $a2
$a0 = 20
p [$b0, $a0]
$b0 += 1
$a0 ||= 99
$a0 &&= $a0 + 1
p [$b0, $a0]
alias $u1 $u2
p [defined?($u1), defined?($u2), $u1]
$u1 = 3
p [defined?($u2), $u2]
$c1 = 1; $c2 = 2
alias $c1 $c2
p [$c1, $c2]
$d0 = :d
alias $d1 $d0
alias $d2 $d1
$d2 = :e
p [$d0, $d1, $d2]
$e0 = :e0; $e1 = :e1
alias $e2 $e0
alias $e0 $e1
p [$e0, $e1, $e2]
$e2 = :w
p [$e0, $e1, $e2]
$s0 = 1
alias $s0 $s0
p $s0
$prog_name = $0
alias $prog $0
p $prog == $prog_name
"abc" =~ /b/
alias $m0 $~
alias $mm $&
alias $pm $`
alias $po $'
p [$m0[0], $mm, $pm, $po, defined?($mm)]
begin; $mm = 1; rescue NameError => e; p e.message; end
alias $ei $!
begin
  raise "boom"
rescue
  p $ei.message
end
p $ei
begin; $ei = 1; rescue NameError => e; p e.message; end
$k1 = 1; $k2 = 2; $k3 = 3
def rk = $k1
p rk
alias $k1 $k2
p rk
alias $k1 $k3
p rk
3.times { |i| alias $k1 $k2 if i == 1; p [i, $k1] }
