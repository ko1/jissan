# What reflection says of the methods of the core that are written in Ruby and loaded at their first use
# (docs/lazy-core.md), against CRuby: owner, parameters, arity, visibility.
#   ruby tools/core_shapes.rb GARUBY [--all]      (--all: each that differs, not only the first of each kind)
# The list is the table build.rs made (the newest lazydefs.rs under --table DIR, default: target/).
require "open3"
all = ARGV.delete("--all")
dir = (i = ARGV.index("--table")) ? ARGV.slice!(i, 2)[1] : File.expand_path("../target", __dir__)
garuby = File.expand_path(ARGV.shift || abort("usage: core_shapes.rb GARUBY [--table DIR] [--all]"))
ruby = ENV["RUBY"] || File.expand_path("~/ruby/install/master/bin/ruby")
table = Dir["#{dir}/**/out/lazydefs.rs"].max_by { File.mtime(it) } or abort "no lazydefs.rs under #{dir}"
text = File.read(table)
classes = text[/CLASSES: .*? = \[(.*?)\];/m, 1].scan(/\("([^"]+)", (true|false)\)/)
defs = text.scan(/Def \{ name: "((?:[^"\\]|\\.)*)", class: (\d+), file: (\d+), vis: Visibility::(\w+) \}/).reject { it[0].start_with?("__") }
abort "nothing read from #{table}" if defs.size < 100
list = defs.map { |name, c, *| [classes[c.to_i][0], classes[c.to_i][1] == "true", name.gsub("\\\"", "\"").gsub("\\\\", "\\")] }.uniq
program = <<A + list.map { "s(#{it[0].inspect}, #{it[1]}, #{it[2].to_sym.inspect})\n" }.join
def s(c, meta, m)
  k = Object.const_get(c)
  k = k.singleton_class if meta
  x = k.instance_method(m)
  v = %i[public protected private].find { |w| k.__send__(:"\#{w}_method_defined?", m) }
  puts [c + (meta ? "." : "#") + m.to_s, x.owner.inspect, x.parameters.inspect, x.arity, v].join("\\t")
rescue NameError
  puts [c + (meta ? "." : "#") + m.to_s, "none"].join("\\t")
end
A
run = lambda do |b|
  out, err, st = Open3.capture3(b, "-", stdin_data: program)
  out, err, st = Open3.capture3(b, File.expand_path(File.join(ENV["TMPDIR"] || "/tmp", "core_shapes_#{$$}.rb")).tap { File.write(it, program) }) unless st.success?
  abort "#{b}: #{err.lines.first}" unless st.success?
  out.lines(chomp: true).to_h { |l| l.split("\t").then { [it[0], it[1..]] } }
ensure
  f = File.join(ENV["TMPDIR"] || "/tmp", "core_shapes_#{$$}.rb")
  File.delete(f) if File.exist?(f)
end
want, got = run.(ruby), run.(garuby)
abort "not all were printed: #{want.size} and #{got.size} of #{list.size}" unless want.size == list.size && got.size == list.size
extra, there = list.map { it[0] + (it[1] ? "." : "#") + it[2] }.partition { want[it] == ["none"] }
puts "#{list.size} methods in the table; #{extra.size} are none in CRuby#{": #{extra.join(" ")}" unless extra.empty?}"
%w[owner parameters arity visibility].each_with_index do |what, j|
  bad = there.reject { want[it][j] == got[it][j] }
  puts "#{what}: #{there.size - bad.size} of #{there.size} the same"
  bad.first(all ? bad.size : 5).each { puts "  #{it}: actual #{got[it][j]}  expected #{want[it][j]}" }
end
same = there.count { want[it] == got[it] }
puts "all four: #{same} of #{there.size}"
