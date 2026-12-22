#!/usr/bin/env ruby
# Makes crates/jissan/tests/as_expected.txt: what GNU `as` assembles the instructions of
# tests/encode.rs to.  Run from anywhere in the repository:
#
#   ruby crates/jissan/tests/gen_as.rb
#
# Needs cargo, as, objcopy and nm (binutils).  Work files go to a directory under TMPDIR that
# is removed at the end.

require "tmpdir"
require "open3"

here = __dir__
root = File.expand_path("../../..", here)

def run(*cmd, **opt)
  out, status = Open3.capture2e(*cmd, **opt)
  abort "#{cmd.join(' ')} failed:\n#{out}" unless status.success?
  out
end

Dir.mktmpdir("jissan-as") do |dir|
  cases = File.join(dir, "cases.txt")
  run({ "JISSAN_AS_CASES" => cases }, "cargo", "test", "-q", "-p", "jissan", "--test", "encode", "--",
      "--ignored", "dump_cases", chdir: root)
  texts = File.readlines(cases, chomp: true)

  src = +".intel_syntax noprefix\n.text\n"
  texts.each_with_index { |t, i| src << "L#{i}:\n  #{t}\n" }
  src << "L#{texts.size}:\n"
  File.write(File.join(dir, "t.s"), src)
  run("as", "-o", "t.o", "t.s", chdir: dir)
  run("objcopy", "-O", "binary", "-j", ".text", "t.o", "t.bin", chdir: dir)
  code = File.binread(File.join(dir, "t.bin"))

  addr = {}
  run("nm", "t.o", chdir: dir).each_line do |l|
    a, _, name = l.split
    addr[name[1..].to_i] = a.to_i(16) if name =~ /\AL\d+\z/
  end
  abort "labels missing" unless addr.size == texts.size + 1

  out = texts.each_with_index.map do |t, i|
    bytes = code[addr[i]...addr[i + 1]]
    abort "no bytes for #{t}" if bytes.nil? || bytes.empty?
    "#{bytes.unpack1('H*')}\t#{t}\n"
  end
  File.write(File.join(here, "as_expected.txt"), out.join)
  puts "#{texts.size} cases -> #{File.join(here, 'as_expected.txt')}"
end
