# Assigning non-nil to $/ $, $; $\ warns under :deprecated, through Warning.warn.
def Warning.warn(msg, category: nil)
  print "W<#{msg.split(__FILE__).join("F").inspect} #{category.inspect}>\n"
end
Warning[:deprecated] = false
$/ = "\n"
$/ = "x"
$/ = nil
$, = "a"
$; = "b"
$, = nil
$; = nil
Warning[:deprecated] = true
$/ = "y"
$/ = nil
$/ = "\n"
$, = "a"
$; = "b"
$, = nil
$; = nil
$-0 = "z"
$/ = nil
$-0 = nil
$-F = "q"
$-F = nil
alias $foo $/
$foo = "k"
$/ = nil
begin; $/ = 1; rescue => e; p e; end
p $/
