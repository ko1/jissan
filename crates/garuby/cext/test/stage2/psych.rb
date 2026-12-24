def t(label)
  puts "#{label}: #{yield.inspect}"
rescue Exception => e
  puts "#{label}: raised #{e.class}: #{e.message.lines.first&.chomp}"
end
require "psych"
Y = "a: 1\nb: [1, 2.5, ~, true, 'x']\nc:\n  d: |\n    text\n    more\n  e: >\n    fold\n    ed\nf: &x {g: h}\ni: *x\n? j\n: k\n"
t(:load) { Psych.load(Y, aliases: true) }
t(:types) { Psych.load("- 1\n- 0x1f\n- 1_000\n- 1.5e3\n- .inf\n- -.INF\n- null\n- yes\n- off\n- :sym\n- 'q'\n- \"\\u3042\\n\"\n- 12:30\n", permitted_classes: [Symbol]) }
t(:dump) { Psych.dump({ "a" => [1, 2.5, nil, true, "x: y", "multi\nline\n", ""], "s" => { "b" => "yes", "c" => "1" }, "u" => "あ" }) }
t(:round) { x = { "k" => ["v", { "n" => 1 }], "e" => [], "h" => {} }; Psych.load(Psych.dump(x)) == x }
t(:docs) { Psych.load_stream("--- 1\n--- [a]\n...\n") }
t(:bad) { Psych.load("a: [1") }
t(:bad2) { Psych.load("a: b: c") }
t(:alias_refused) { Psych.load("a: &x 1\nb: *x") }
t(:parse) { Psych.parse("a: [b, c]").to_ruby }
t(:events) { h = Class.new(Psych::Handler) { attr_reader :l; def initialize = @l = []; def scalar(v, *a) = @l << [v, a[2..]]; def start_mapping(*a) = @l << [:map, a]; def end_mapping = @l << :end }.new; Psych::Parser.new(h).parse("a: 'b'\n"); h.l }
t(:safe) { Psych.safe_load("--- !ruby/object:Object {}\n") }
t(:raise_in_handler) { h = Class.new(Psych::Handler) { def scalar(*) = raise(KeyError, "h") }.new; Psych::Parser.new(h).parse("a") }
t(:version) { Psych.libyaml_version }
t(:many) { 200.times.map { |i| Psych.load("a: #{i}\nb: [x, y#{i}]\n")["b"][1] }.last(2) }
puts "done"
