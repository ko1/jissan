# A TypeError of a typed global names the variable as written (an alias, or $-0 / $-F for $/ / $;).
def t
  yield
rescue Exception => e
  p [e.class, e.message]
end
alias $sep $/
alias $cm $,
alias $fs $;
alias $m $~
t { $sep = 3 }
t { $cm = 3 }
t { $fs = 3 }
t { $m = 3 }
t { $-0 = 1 }
t { $-F = 1 }
t { $/ = 1 }
$/ = "\n"
$-0 = "x"
p [$/, $-0, $-0.equal?($/)]
$/ = "\n"
$; = "-"
p [$-F, $-F.equal?($;)]
$-F = nil
p $;
p [defined?($-0), defined?($-F), global_variables.include?(:"$-0")]
