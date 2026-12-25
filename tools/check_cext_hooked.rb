# check_cext_hooked.rb [-v] [TREE]: is every function of cext/api.rs that may run Ruby in HOOKED of cext/gcext.c (docs/cext.md 10.1)?
# One that is not leaves the copies of IOs (`rb_io_t`) as they were before the Ruby code ran.  Exit 1 if one is not.
#
# What runs Ruby has the VM (`&mut Vm`) and `top`, the first free register: a function takes that as an argument, or finds it
# itself.  So a function of the table may run Ruby if its body
#   - has `a.top()` or `a.blk`, or hands on `a` (the `Args` of the call), or
#   - calls one of src/ that takes no top (nor `Args`) and finds it itself: from `ec.sp`, as a literal 0, or by calling
#     another such one (`Vm::frozen_error` calls the program's `inspect`).
# Methods of `Vm` and functions with a `vm` are told apart by their names only: a name that is in two files counts for both.
root = ARGV.find { |x| x != "-v" } || File.expand_path("..", __dir__)
src = "#{root}/crates/garuby/src"
api = File.read("#{src}/cext/api.rs")
c = File.read("#{root}/crates/garuby/cext/gcext.c")

# In no need of it: why.
EXEMPT = {
  "block_proc" => "Vm::block_to_proc makes a Proc of the block's record; its `top` is the number of frames, and it calls nothing",
  "frame" => "compares `a.blk` with NO_BLOCK, and reads the frame",
}

strip = ->(s) { s.gsub(%r{//[^\n]*}, "").gsub(/"(?:\\.|[^"\\])*"/m, '""') }
hooked = c[/#define HOOKED\(X\).*?\nHOOKED\(X\)/m].to_s.scan(/X\([^,]+?, *(\w+), *\(/).flatten
body = strip.(api)[/^api! \{.*?^\}/m] or abort "check_cext_hooked: no api! in api.rs"
funs = body.split(/^    fn /).drop(1).to_h { |s| [s[/\A\w+/], s] }
abort "check_cext_hooked: no functions, or no HOOKED" if funs.empty? || hooked.empty?

# The functions of src/ with a `&mut Vm`: [key, arguments, body]; the key is ".name" for a method of `Vm`, "name" for another.
# (rustfmt's form: the end of one is a brace in the column it starts in)
find = lambda do |text|
  vm = false
  strip.(text).scan(/^(impl[^\n]*)|^( *)(?:pub(?:\([\w: ]+\))? )?(?:const |unsafe |extern "" )*fn (\w+)(?:<[^(]*>)?\((.*?)\)([^\n]*\}\n|[^\n]*;\n|.*?^\2\}\n)/m).filter_map do |i, _, n, a, b|
    next (vm = i =~ /^impl(?:<[^>]*>)? Vm\b/; nil) if i
    next [".#{n}", a, b] if vm && a =~ /\A\s*&mut self/
    [n, a, b] if a =~ /\bvm: &(?:'\w+ )?mut Vm/
  end
end
all = Dir["#{src}/**/*.rs"].sort.reject { |f| f.end_with?("cext/api.rs") }.flat_map { |f| find.(File.read(f)) }
# (api.rs's own helpers are what their names mean there)
helpers = strip.(api).sub(body, "")
mine = helpers.scan(/^fn (\w+)/).flatten
all = all.reject { |n, _, _| mine.include?(n) } + find.(helpers)
abort "check_cext_hooked: only #{all.size} functions with a VM in src/" if all.size < 900
calls = ->(b) { b.scan(/\b(?:vm|self)(\.\w+)\(|\b(\w+)(?:::<[^(]*>)?\((?:vm|self)\b/).map { |m, f| m || f }.uniq }
own, takes = all.partition { |_, a, _| a !~ /\btop: usize|\bArgs\b/ }
last = takes.select { |_, a, _| a =~ /\btop: usize,?\s*\z/ }.map { |n, _, _| n.delete(".") }.uniq
zero = /\b(?:#{last.join("|")})\((?:[^()]|\((?:[^()]|\([^()]*\))*\))*, 0\)/
finds = own.select { |_, _, b| b =~ /(?<!&mut )\b(?:self|vm)\.ec\.sp\s*[),]|let top = (?:self|vm)\.ec\.sp/ || b =~ zero }.map(&:first).uniq
first = finds.dup
rest = own.reject { |n, _, _| finds.include?(n) }.map { |n, _, b| [n, calls.(b)] }
until (more = rest.select { |n, l| (l & finds).any? }).empty?
  finds.concat(more.map(&:first).uniq)
  rest -= more
end
if ARGV.include?("-v")
  puts "find a top themselves: #{first.sort.join(" ")}", "call one of these: #{(finds - first).sort.join(" ")}"
end

by = funs.transform_values do |s|
  [("a.top()" if s =~ /\btop\(\)/), ("a.blk" if s =~ /\ba\.blk\b/), ("a" if s.gsub("vm.recv(a)", "") =~ /[(,] *[&*]?a *[,)]/), *(finds & calls.(s)).map { |n| "#{n.delete(".")}()" }].compact
end
bad = by.select { |n, w| !w.empty? && !hooked.include?(n) && !EXEMPT.key?(n) }.map { |n, w| "#{n} may run Ruby (#{w.join(", ")}) and is not HOOKED" }
bad += (hooked - funs.keys).map { |n| "#{n} is HOOKED and not in api.rs" }
bad += EXEMPT.keys.reject { |n| by[n]&.any? && !hooked.include?(n) }.map { |n| "#{n} is EXEMPT for nothing" }
# (the wrappers are the only ones that may call these without the copies)
direct = c.gsub(/^#define X\(ret, name, params, args\).*?^\}/m, "").scan(/\brust->(\w+)\(/).flatten.uniq & hooked
bad += direct.map { |n| "gcext.c calls rust->#{n}, which goes round the wrapper" }
bad.each { |m| puts "check_cext_hooked: #{m}" }
puts "cext: #{funs.size} functions, #{by.count { |_, w| w.any? }} may run Ruby, #{hooked.size} hooked, #{bad.size} wrong"
exit bad.empty?
