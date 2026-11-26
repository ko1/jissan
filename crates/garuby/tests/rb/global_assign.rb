# `$x op= v`, `$x ||= v`, `$x &&= v`.

$n = 1
$n += 2
p $n
$n *= 3
p $n
$s ||= "set"
$s ||= "again"
p $s
$m &&= 1
p $m
$s &&= $s + "!"
p $s
$a = []
$a <<= 1
p $a
p((1..3).map { $n -= 1 })
def bump = $n += 10
p bump, $n
