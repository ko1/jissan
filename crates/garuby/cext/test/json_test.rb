# json's parser and generator (C) and racc's cparse, against CRuby's output.
require "json"
abort "not the C parser: #{JSON::Parser}" unless JSON::Parser.name == "JSON::Ext::Parser"

def t(label)
  puts "#{label}: #{yield.inspect}"
rescue Exception => e
  puts "#{label}: raised #{e.class}: #{e.message.lines.first&.chomp}"
end

DOC = { "a" => [1, -2, 3.5, 1e100, nil, true, false], "b" => { "c" => "d\n\t\"\\\u3042\u{1f600}", "" => [] }, "big" => 2**70, "e" => {} }
t(:generate) { JSON.generate(DOC) }
t(:pretty) { JSON.pretty_generate(DOC) }
t(:round) { JSON.parse(JSON.generate(DOC)) == DOC }
t(:parse) { JSON.parse('{"a": [1, 2.5, -3e2, "x\u00e9\\u3042\\ud83d\\ude00\\n"], "b": {"c": null, "d": [true, false]}, "n": 123456789012345678901234567890}') }
t(:symbolize) { JSON.parse('{"a": {"b": 1}, "c": [{"d": 2}]}', symbolize_names: true) }
t(:freeze) { x = JSON.parse('{"a": ["b"]}', freeze: true); [x.frozen?, x["a"].frozen?, x["a"][0].frozen?] }
t(:nan) { JSON.parse("[NaN, Infinity, -Infinity]", allow_nan: true) }
t(:nan_refused) { JSON.parse("[NaN]") }
t(:nan_generate) { JSON.generate([Float::NAN]) }
["", "[1,", "{\"a\" 1}", "[1 2]", "nul", "\"abc", "[1]x", "{1:2}", "[\"\\u12\"]", "[01]", "-"].each { |s| t("bad #{s}") { JSON.parse(s) } }
t(:nesting) { JSON.parse("[" * 101 + "]" * 101) }
t(:nesting_ok) { JSON.parse("[" * 101 + "]" * 101, max_nesting: 0).flatten }
a = []; a << a
t(:recursive) { JSON.generate(a) }
class Pt; def initialize(x) = @x = x; def to_json(*a) = { "x" => @x }.to_json(*a); end
class Ps; def to_s = "ps!"; end
class Ph; def to_h = { h: 1 }; end
t(:to_json) { JSON.generate([Pt.new(1), { Pt.new([2]) => Pt.new(3) }].map { |x| x.is_a?(Hash) ? x.values : x }) }
t(:to_s) { JSON.generate([Ps.new, :sym, 1..2]) }
t(:keys) { JSON.generate({ 1 => 2, nil => 3, :s => 4, 1.5 => 5 }) }
t(:raise_in_to_json) { o = Object.new; def o.to_json(*) = raise(KeyError, "mine"); JSON.generate([1, [o]]) }
t(:throw_in_to_json) { o = Object.new; def o.to_json(*) = throw(:out, 7); catch(:out) { JSON.generate([1, [o]]) } }
t(:script_safe) { JSON.generate("</script>\u2028", script_safe: true).codepoints }
t(:ascii_only) { JSON.generate("\u3042\u{1f600}", ascii_only: true) }
t(:methods) { [1.to_json, "a".to_json, nil.to_json, [1].to_json, { a: 1 }.to_json, 1.5.to_json, true.to_json] }
t(:state) { s = JSON::State.new(indent: "  ", space: " "); [s.indent, s.space, s.max_nesting, s.generate([1, { "a" => 2 }])] }
t(:float) { [0.1, 1e-7, 123456789.125, 1e22, 1e23, -0.0, 5e-324, 1.7976931348623157e308].map(&:to_json) }
t(:float_parse) { JSON.parse("[0.1, 1e-7, 1.7976931348623157e308, 5e-324, 123456789012345678.5, 0.30000000000000004]") }
t(:decimal) { JSON.parse("[1.25]", decimal_class: Float) }
t(:big) do
  rows = 300.times.map { |i| { "id" => i, "name" => "row #{i}", "v" => [i / 3.0, i.even?, nil], "s" => "x" * (i % 40) } }
  s = JSON.generate(rows)
  [s.size, JSON.parse(s) == rows, s.sum]
end
t(:many) { n = 0; 300.times { |i| n += JSON.parse("[#{i}, {\"k\": \"v#{i}\"}]")[1]["k"].size }; n }
t(:dump_load) { JSON.load(JSON.dump({ a: nil, b: [1] })) }

$LOAD_PATH << ENV["RACC_LIB"] if ENV["RACC_LIB"]
require "racc/parser"
puts "racc: #{Racc::Parser::Racc_Runtime_Type}"
# exp: exp '+' term | exp '-' term | term;  term: term '*' prim | prim;  prim: '(' exp ')' | NUM   (racc 1.8.1's tables)
eval File.read(File.join(__dir__, "calc.tab.rb"))
t(:calc) { ["1+2*3", "(1+2)*3-4", "2*(3+4)*5", "7"].map { |s| Calc.new.run(s) } }
t(:calc_yy) { ["1+2*3", "(8-3)*2"].map { |s| Calc.new.run_yy(s) } }
t(:calc_error) { Calc.new.run("1+*2") }
t(:calc_raise) { Calc.new.run("1+999") }
t(:calc_many) { 200.times.sum { |i| Calc.new.run("#{i}+(2*#{i}-1)") } }
puts "done"
