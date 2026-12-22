#!/usr/bin/env ruby
# frozen_string_literal: true
# jitfuzz: one program (a file, or a seed) under CRuby and every mode of garuby; prints what differs.
#   ruby one.rb --garuby BIN FILE|SEED [MODE...]
require 'optparse'
require 'tmpdir'
require_relative 'lib'

opt = { lines: 4 }
OptionParser.new do |o|
  o.banner = 'usage: one.rb --garuby BIN [--lines N] FILE|SEED [MODE...]'
  o.on('--garuby BIN') { |v| opt[:garuby] = v }
  o.on('--lines N', Integer) { |v| opt[:lines] = v }
end.parse!
src = ARGV.shift or abort 'usage: one.rb --garuby BIN FILE|SEED [MODE...]'
text = src =~ /\A\d+\z/ ? JitFuzz.generate(src.to_i) : File.read(src)
runner = JitFuzz::Runner.new(garuby: opt[:garuby])
Dir.mktmpdir('jitfuzz-one') do |dir|
  File.write(File.join(dir, 't.rb'), text)
  res, found = runner.evaluate(dir, only: ARGV.empty? ? JitFuzz::MODES.keys : ARGV)
  print JitFuzz.report(res, found)
  show = lambda do |an, bn|
    a = res[an]
    b = res[bn]
    next unless a && b
    x = a.out.lines
    y = b.out.lines
    n = 0
    [x.size, y.size].max.times do |i|
      next if x[i] == y[i]
      puts "#{an}:#{i + 1}: #{(x[i] || "<end>\n").chomp[0, 300]}", "#{bn}:#{i + 1}: #{(y[i] || "<end>\n").chomp[0, 300]}"
      break if (n += 1) >= opt[:lines]
    end
  end
  show.('cruby', 'interp')
  JitFuzz::MODES.each { |name, (_, _, base)| show.(base, name) if base && res[name] }
end
