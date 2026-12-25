#!/usr/bin/env ruby
# Lists the instruction names printed by crates/garuby/src/{insn,code}.rs and reports those
# without a row (<td class="name">NAME</td>) in docs/bassan.html.  Writes nothing.
root = File.expand_path("..", __dir__)
names = []
insn = File.read("#{root}/crates/garuby/src/insn.rs")
code = File.read("#{root}/crates/garuby/src/code.rs")
insn.scan(/write!\(f, "(?:\{\w+\} = )?([a-z_]+)[ "]/) { names << $1 }
insn.scan(/BinaryOp::\w+ => "(opt_\w+)"/) { names << $1 }
insn.scan(/define_\{\}/) { names.push("define_class", "define_module") }
code.scan(/write!\(f, "(?:v\{\w+\} = )?([a-z_]+)[ "]/) { names << $1 }
names -= %w[jump branch branch_nil return move shadow] # terminators / linear-code only
names.uniq!
doc = File.read("#{root}/docs/bassan.html")
rows = doc.scan(%r{<td class="name">([a-z_]+)</td>}).flatten
rows -= %w[jump branch branch_nil return unreachable] # section 2
missing = names - rows
stale = rows - names
puts "instructions in code: #{names.size}, rows in doc: #{rows.uniq.size}"
puts "missing from docs/bassan.html: #{missing.sort.join(', ')}" unless missing.empty?
puts "in docs/bassan.html but not printed by the code: #{stale.sort.join(', ')}" unless stale.empty?
exit(missing.empty? ? 0 : 1)
