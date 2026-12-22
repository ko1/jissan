#!/usr/bin/env ruby
# frozen_string_literal: true
# jitfuzz reducer: makes a program smaller while it still shows the same finding.
#   ruby reduce.rb --garuby BIN --mode jit1 FILE > small.rb
# What "the same finding" is (--kind): jit: MODE and its base mode (lib.rb) differ, and CRuby still
# runs the program; crash: MODE crashes; timeout: MODE does not end (CRuby does); interp: CRuby and
# garuby without the JIT differ.  --match REGEXP: the finding's key (the first differing lines, as
# in log.txt) must match too, so that the program does not slide to another bug.
require 'optparse'
require 'tmpdir'
require_relative 'lib'

opt = { kind: 'jit', mode: 'jit1', match: nil, timeout: 4, work: nil, agree: true }
OptionParser.new do |o|
  o.banner = 'usage: reduce.rb --garuby BIN [--kind jit|crash|timeout|interp] [--mode MODE] [--match RE] FILE'
  o.on('--garuby BIN') { |v| opt[:garuby] = v }
  o.on('--kind K') { |v| opt[:kind] = v }
  o.on('--mode M') { |v| opt[:mode] = v }
  o.on('--match RE') { |v| opt[:match] = Regexp.new(v) }
  o.on('--timeout SEC', Integer) { |v| opt[:timeout] = v }
  o.on('--work DIR') { |v| opt[:work] = v }
  o.on('-o FILE', 'also write the program here after every step that made it smaller') { |v| opt[:save] = v }
  o.on('--[no-]agree', 'jit: the base mode must print what CRuby prints (default)') { |v| opt[:agree] = v }
end.parse!
file = ARGV[0] or abort 'usage: reduce.rb --garuby BIN [--kind K] [--mode M] FILE'
abort "jitfuzz: no mode #{opt[:mode]}" unless JitFuzz::MODES.key?(opt[:mode])

runner = JitFuzz::Runner.new(garuby: opt[:garuby], timeout: opt[:timeout])
dir = opt[:work] || Dir.mktmpdir('jitfuzz-reduce')
FileUtils.mkdir_p(dir)
$tests = 0

# does this text still show the finding?
check = lambda do |lines, agree|
  $tests += 1
  File.write(File.join(dir, 't.rb'), lines.join("\n") + "\n")
  c = runner.cruby(dir)
  return false if c.timeout? || c.status.start_with?('signal') || c.err =~ /SyntaxError|syntax error|NoMemoryError|SystemStackError/
  mode = opt[:mode]
  base = JitFuzz::MODES[mode][2] || 'interp'
  key = nil
  ok = case opt[:kind]
       when 'crash'
         r = runner.mode(dir, mode)
         key = runner.crash_key(r)
         r.crash?
       when 'timeout'
         runner.mode(dir, mode).timeout?
       when 'interp'
         g = runner.mode(dir, 'interp')
         key = runner.diff_key(c, g)
         !g.crash? && !g.timeout? && (g.out != c.out || g.status != c.status)
       else
         b = runner.mode(dir, base)
         r = runner.mode(dir, mode)
         key = runner.diff_key(b, r)
         !b.crash? && !b.timeout? && !r.crash? && !r.timeout? && !r.same?(b) &&
           (!agree || base != 'interp' || (b.out == c.out && b.status == c.status))
       end
  ok && (opt[:match].nil? || key.to_s =~ opt[:match])
end

lines = File.read(file).lines.map(&:chomp)
agree = opt[:agree] && check.(lines, true)
abort 'jitfuzz: the program does not show the finding (try --no-agree, another --mode or --kind)' unless check.(lines, agree)
warn "reduce: #{lines.size} lines, base agrees with CRuby: #{agree}"

indent = ->(l) { l[/\A */].size }
# the lines of the construct that starts at i: up to its closing line
extent = lambda do |ls, i|
  return i if i + 1 >= ls.size || ls[i + 1].strip.empty? || indent.(ls[i + 1]) <= indent.(ls[i])
  j = i + 1
  j += 1 while j < ls.size && (ls[j].strip.empty? || indent.(ls[j]) > indent.(ls[i]))
  j < ls.size && indent.(ls[j]) == indent.(ls[i]) && ls[j].strip =~ /\A(end|\}|else|elsif|when|rescue|ensure)/ ? j : j - 1
end

try = lambda do |cand|
  next false if cand.size >= lines.size && cand == lines
  if check.(cand, agree)
    lines = cand
    File.write(opt[:save], lines.join("\n") + "\n") if opt[:save]
    true
  else
    false
  end
end

# split a parenthesized `(A op B)` at its top-level operator
split_binary = lambda do |inner|
  depth = 0
  k = 0
  while k < inner.size
    ch = inner[k]
    if ch == '(' || ch == '[' || ch == '{' then depth += 1
    elsif ch == ')' || ch == ']' || ch == '}' then depth -= 1
    elsif ch == '"' then return nil
    elsif depth == 0 && ch == ' ' && (m = inner[k..].match(/\A (\S{1,3}) /)) && m[1] =~ /\A[-+*\/%&|^<>=!?:]+\z/
      return [inner[0...k], inner[(k + m[0].size)..]]
    end
    k += 1
  end
  nil
end

loop do
  before = lines.size
  chars = lines.sum(&:size)
  # 1. whole constructs, the largest first; then their wrapping; then single lines
  i = 0
  while i < lines.size
    j = extent.(lines, i)
    if j > i
      next if try.(lines[0...i] + lines[(j + 1)..])
      closes = lines[j].strip =~ /\A(end|\})/
      next if closes && try.(lines[0...i] + lines[(i + 1)...j] + lines[(j + 1)..])
    elsif try.(lines[0...i] + lines[(i + 1)..])
      next
    end
    i += 1
  end
  # 2. expressions
  lines.each_index do |n|
    changed = true
    while changed
      changed = false
      l = lines[n]
      l.to_enum(:scan, /\(/).map { Regexp.last_match.begin(0) }.reverse_each do |p|
        depth = 0
        q = (p...l.size).find { |k| depth += 1 if l[k] == '('; depth -= 1 if l[k] == ')'; depth == 0 }
        next unless q
        inner = l[(p + 1)...q]
        outs = []
        if l[0...p].end_with?('__lim') then outs << l[0...(p - 5)] + inner + l[(q + 1)..]
        elsif (ab = split_binary.(inner))
          ab.each { |x| outs << l[0...p] + x + l[(q + 1)..] }
        end
        outs.each do |cand|
          c = lines.dup
          c[n] = cand
          if try.(c)
            changed = true
            break
          end
        end
        break if changed
      end
    end
  end
  # 3. loop bounds and conditions
  lines.each_index do |n|
    l = lines[n]
    if (m = l.match(/\A(\s*(?:while|until) \w+ (?:<|>=) )(\d+)\z/)) && m[2].to_i > 2
      [2, 31, 35].each do |k|
        next if k >= m[2].to_i
        c = lines.dup
        c[n] = "#{m[1]}#{k}"
        break if try.(c)
      end
    elsif (m = l.match(/\A(.*\S) (if|unless) .*\z/)) && l !~ /\A\s*(if|unless|elsif) /
      c = lines.dup
      c[n] = m[1]
      try.(c)
    end
  end
  warn "reduce: #{lines.size} lines, #{$tests} tests"
  break if lines.size == before && lines.sum(&:size) == chars
end
FileUtils.rm_rf(dir) unless opt[:work]
puts lines
