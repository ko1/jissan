# A def on one line whose heredoc has its body after the end of the def's node (Loc): what only the
# compiler tells is looked for in the text of the node, which does not have the heredoc.
$out = []
def Warning.warn(m, **) = $out << m[/warning: .*/]
def foo(x) = x
def try(name, src, call)
  $out.clear
  r = begin
    eval(src)
  rescue SyntaxError => e
    "SyntaxError when read"
  end
  c = begin
    r.is_a?(Symbol) ? send(call) : :none
  rescue ScriptError, StandardError => e
    [e.class, e.message.lines.first.chomp]
  end
  p [name, r, c, $out]
end
try "bad Regexp", "def a1 = foo(<<A)\n\#{/[z-a]/}\nA\n", :a1
try "bad Regexp, end", "def a2; foo(<<A); end\n\#{/[z-a]/}\nA\n", :a2
try "bad %r", "def a3 = foo(<<A)\n\#{%r{[z-a]}}\nA\n", :a3
try "yield in class <<", "def a4 = foo(<<A)\n\#{class << self; yield; end}\nA\n", :a4
try "retry in a block", "def a5; begin; raise; rescue; foo(<<A); end; end\n\#{[1].each { retry }}\nA\n", :a5
$VERBOSE = true
try "warning", "def a6 = foo(<<A)\n\#{/[aa]/}\nA\n", :a6
$VERBOSE = false
# an eval of the same text again: `/o` is of each eval
p(3.times.map { |i| eval("def a7(i) = foo(<<A)\n\#{/x\#{i}/o.source}\nA\na7(i)") })
p(3.times.map { |i| eval("def a8(i) = foo(/x\#{i}/o.source)\na8(i)") })
$out = []
["<<A", "<<-A", "<<~A", "<<\"A\"", "<<-'A'", "<<é", "[<<A, 1].first", "\"\#{<<A}\""].each_with_index do |h, i|
  term = h[/[Aé]/]
  try h, "def b#{i} = foo(#{h})\n\#{/[z-a]/}\n#{term}\n", :"b#{i}"
end
