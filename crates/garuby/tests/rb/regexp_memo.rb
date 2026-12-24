# (re-1) Patterns that take time that doubles with each character, without a memory of what failed; in look-arounds, atomic
# groups and counted repeats too.  GARUBY_RE_MEMO is not set here: the texts are long enough.
def t(re, s) = p([re, re.match?(s), re.match(s)&.offset(0)])
[20, 3000].each do |n|
  a = "a" * n
  t(/(a*)*[bc]/, a)
  t(/^(a+)+$/, a + "b")
  t(/a*?[bc]/, a)
  t(/^(?:a|aa|ab)*$/, a + "c")
  t(/(?:a?){20}a{20}[bc]/, a)
  t(/(.*)(.*)(.*)=[zZ]/, "x=" * n)
  t(/(?:(?=a*b)a|a)*[cd]/, a)
  t(/(?:(?=a*?[xy])a|a)*[cd]/, a)
  t(/(?:(?!a*b)a|b)*[cd]/, a)
  t(/(?:(?>a+)|b)*[cd]/, a)
  t(/(?>a*?[bc]|a)*[cd]/, a)
  t(/(?:(?=(?:a|aa)+$)a)*[cd]/, a)
  t(/(?:(?<!b)a|aa)*[cd]/, a)
  t(/a{0,30}a{0,30}a{0,30}[bc]/, a)
  t(/a{0,30}?a{0,30}?a{0,30}?[bc]/, a)
  t(/(?:abcdefghijklmnopqrstuvwxyz|a){3,200}[bc]/, a)
  t(/(?:ss|s|ß)*[bc]/i, "Ssß" * (n / 3))
  t(/[[:word:]]*é+/i, "é" + "ßS" * (n / 3))
  t(/(?:a|b|ab)*?[cd]/, "ab" * n)
  t(/(?:[^"\\]|\\.|[^"])*"/, "\\x" * n)
end
# Loops where the next character says which way: each start went through the whole text again, and a look-ahead that matches
# at each turn goes on without a failure.  (Quadratic: 40 s or more; the timeout says so.)
Regexp.timeout = 15
t2 = ->(re, s) { p([re, (re.match?(s) rescue $!.class)]) }
n = 50_000
t2[/(?:ab)*c\d/, "ab" * n + "c!"]
t2[/(?:a|b)*c\d/, "ab" * n + "c!"]
t2[/(?:(?=(?:ab)*c)ab|ab)*d\d/, "ab" * n + "cd!"]
t2[/(?:(?=a*b)a|a)*c\d/, "a" * n + "bc!"]
t2[/^(?:\w+\s?)*$/, "ab " * n + "!"]
t2[/(?:(?:ab){2,}x?)*c\d/, "ab" * n + "c!"]
t2[/(?:a(?>(?:ba)*)b?)*c\d/, "ab" * n + "c!"]
