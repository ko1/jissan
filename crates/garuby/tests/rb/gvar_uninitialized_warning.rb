# $VERBOSE = true: reading a global that was never set warns; `||=`, defined? and a set global do not.
def Warning.warn(m, **) = puts("warning: " + m.split("warning: ").last)
p $undef1
$VERBOSE = true
x = $undef2
p defined?($undef3)
$set = 1
p $set
$nilset = nil
p $nilset
$gw_a ||= 1
$gw_b &&= 1
p $gw_c
p $gw_a, $gw_b
alias $al $alsrc
p $al
$alsrc = 3
p $al
p $~, $_, $0.class
$VERBOSE = false
p $undef4
$VERBOSE = nil
p $undef5
