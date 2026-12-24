#!/usr/bin/env ruby
# frozen_string_literal: true
# make test, old binary against new binary, line by line (tools/gate.sh calls it; docs/tests.md "make test の比較").
#   mt_cmp.rb --old LOGDIR --new LOGDIR --harness DIR [--flaky FILE] [--cache DIR]      exit 1 if any line went PASS -> FAIL
#   mt_cmp.rb flaky --old LOGDIR --new LOGDIR --harness DIR [--cache DIR]               the lines that differ between two runs
# LOGDIR is what gate.sh's panic_log.sh wrote while run_specs.rb ran the tests: out/<md5>.o (stdout), rc/<md5>
# ("exit-status uncaught-exception-flag panicked-flag") of each program, named by the md5 of its text.
# A line is "PASS" when it is the same as the line of CRuby's output at the same place (as run_specs.rb counts).
# CRuby is run here for the programs whose output differs between the two (the reference of run_specs.rb is not kept).
#   - Only lines of a program whose output differs are looked at.  A line that is not CRuby's in both is not a regression.
#   - A program that prints one line more or less early shifts every line after it: those lines are regressions (the
#     output did change), and the listing says "shift" when the lines after the first one all differ and all
#     were PASS in old; the cause is the first line.
#   - Lines named in --flaky (`path/under/t:LINE`, '#' comments) are the ones that change between two runs of the same
#     binary; they are listed apart and do not fail.
#   - A program that ends with a non-zero exit status, an uncaught exception or a panic with new but not with old
#     fails.  (run_specs.rb reads stdout only.)  Ones that stop with old but not new are listed.
require 'optparse'
require 'digest'
require 'fileutils'
require 'open3'

ORACLE = ENV['RUBY'] || "#{Dir.home}/ruby/install/master/bin/ruby"
opt = {}
mode = ARGV.first == 'flaky' ? ARGV.shift : 'cmp'
OptionParser.new do |o|
  o.on('--old D') { |v| opt[:old] = v }
  o.on('--new D') { |v| opt[:new] = v }
  o.on('--harness D') { |v| opt[:harness] = v }
  o.on('--flaky F') { |v| opt[:flaky] = v }
  o.on('--cache D') { |v| opt[:cache] = v }
end.parse!
%i[old new harness].each { |k| abort "need --#{k}" unless opt[k] }
cache = opt[:cache] || "#{opt[:new]}/ref"
FileUtils.mkdir_p(cache)

# md5 (12 hex) of each program of the harness => its path under t/
names = {}
Dir["#{opt[:harness]}/t/**/*.rb"].each { |f| names[Digest::MD5.file(f).hexdigest[0, 12]] ||= f.delete_prefix("#{opt[:harness]}/t/") }

def outs(dir) = Dir["#{dir}/out/*.o"].to_h { [File.basename(_1, '.o'), _1] }
def rcs(dir) = Dir["#{dir}/rc/*"].to_h { [File.basename(_1), File.read(_1).split.map(&:to_i)] }

def ref_lines(m, src, cache)
  c = "#{cache}/#{m}.ref"
  unless File.exist?(c)
    # run_specs.rb runs CRuby in the gate's own cwd, on a temporary copy
    FileUtils.mkdir_p("#{cache}/cwd")
    out, = Open3.capture3('timeout', '-k', '2', '120', ORACLE, src, chdir: "#{cache}/cwd", stdin_data: '', binmode: true)
    File.binwrite(c, out)
  end
  File.binread(c).lines
end

old = outs(opt[:old])
new = outs(opt[:new])
flaky = opt[:flaky] && File.exist?(opt[:flaky]) ? File.readlines(opt[:flaky], chomp: true).reject { _1.empty? || _1.start_with?('#') } : []
regress = {}   # path => [lines]
flaked = {}
improved = 0
unmapped = 0
(old.keys & new.keys).sort.each do |m|
  a = File.binread(old[m])
  b = File.binread(new[m])
  next if a == b
  path = names[m]
  unless path
    unmapped += 1
    next
  end
  r = ref_lines(m, File.expand_path("#{opt[:harness]}/t/#{path}"), cache)
  al = a.lines
  bl = b.lines
  bad = []
  n = [al.size, bl.size, r.size].max
  n.times do |i|
    pa = al[i] == r[i]
    pb = bl[i] == r[i]
    if mode == 'flaky'
      bad << i + 1 if pa != pb
    elsif pa && !pb
      bad << i + 1
    elsif !pa && pb
      improved += 1
    end
  end
  next if bad.empty?
  (mode == 'flaky' ? flaked : regress)[path] = bad
end

if mode == 'flaky'
  flaked.sort.each { |p, ls| ls.each { |l| puts "#{p}:#{l}" } }
  exit 0
end

lines_total = 0
real = {}
regress.sort.each do |p, ls|
  ok, fl = ls.partition { !flaky.include?("#{p}:#{_1}") }
  flaked[p] = fl unless fl.empty?
  next if ok.empty?
  real[p] = ok
  lines_total += ok.size
end

# the programs that stop: exit status != 0, uncaught exception, panic
ro = rcs(opt[:old])
rn = rcs(opt[:new])
stops = ->(v) { v && (v[0] != 0 || v[1] != 0 || v[2] != 0) }
newstop = (rn.keys.select { stops.(rn[_1]) && !stops.(ro[_1]) && ro.key?(_1) }).sort
fixed = (rn.keys.select { stops.(ro[_1]) && !stops.(rn[_1]) && ro.key?(_1) }).sort
name = ->(m) { names[m] || "(a program of changed text: #{m})" }

puts "MTCMP old #{old.size} programs, new #{new.size}; #{lines_total} lines PASS -> FAIL in #{real.size} programs; " \
     "#{improved} lines FAIL -> PASS; #{flaked.values.sum(&:size)} flaky lines not counted; #{unmapped} programs not mapped"
real.each do |p, ls|
  shift = ls.size > 20 && ls.each_cons(2).all? { |x, y| y == x + 1 }
  puts "REGRESSED #{p}: #{ls.first(12).join(',')}#{',...' if ls.size > 12} (#{ls.size} lines#{'; shift: every line after the first differs' if shift})"
end
flaked.each { |p, ls| puts "flaky #{p}: #{ls.first(8).join(',')}" }
newstop.each { puts "NEWSTOP #{name.(_1)}: exit status / uncaught exception / panic only with new (#{rn[_1].join(' ')}; old #{ro[_1].join(' ')})" }
puts "stop only with old (fixed): #{fixed.size}#{": #{fixed.first(8).map(&name).join(' ')}" unless fixed.empty?}"
puts "stop with both: #{rn.keys.count { stops.(rn[_1]) && stops.(ro[_1]) }}, only new #{newstop.size}"
exit(real.empty? && newstop.empty? ? 0 : 1)
