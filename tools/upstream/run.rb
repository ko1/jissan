#!/usr/bin/env ruby
# frozen_string_literal: true
# CRuby's own tests on garuby, as they are: ruby/spec (through mspec) and bootstraptest.
#   run.rb --garuby BIN --out DIR spec  [language core/array ..]     (default: language core)
#   run.rb --garuby BIN --out DIR btest [flow class ..]              (default: every test_*.rb)
#   --jit: GARUBY_JIT=1, threshold 1 (--jit-threshold N: another one).  --jobs N (default 2).
#   --cruby: the oracle itself (the control).  --rev REV: the sources of this CRuby revision, not the oracle's
#   (the gate pins them to the revision of its baseline: tools/upstream/baseline/)
# The sources are those of the oracle's revision (`git archive` of ~/ruby/src/master into DIR/src), so
# they are never older or newer than the CRuby that garuby is compared with elsewhere.
# DIR/<spec|btest>.tsv has a line per file, DIR/logs/ what each printed.  Exit status 1 if a file gave no
# count at all; failures are only counted (this is a measurement, not yet a gate: docs/tests.md).
require 'optparse'
require 'fileutils'

ORACLE = ENV['RUBY'] || "#{Dir.home}/ruby/install/master/bin/ruby"
CRUBY_GIT = ENV['CRUBY_GIT'] || "#{Dir.home}/ruby/src/master"
opt = { jobs: 2 }
OptionParser.new do |o|
  o.on('--garuby BIN') { |v| opt[:garuby] = File.expand_path(v) }
  o.on('--out DIR') { |v| opt[:out] = File.expand_path(v) }
  o.on('--jobs N', Integer) { |v| opt[:jobs] = v }
  o.on('--jit') { opt[:jit] = true }
  o.on('--jit-threshold N', Integer) { |v| opt[:jit] = true; opt[:thr] = v }
  o.on('--rev REV') { |v| opt[:rev] = v }
  o.on('--cruby') { opt[:cruby] = true }
end.parse!
what = ARGV.shift
abort File.foreach(__FILE__).drop(2).take(8).join unless %w[spec btest].include?(what) && opt[:out] && (opt[:garuby] || opt[:cruby])
BIN = opt[:cruby] ? ORACLE : opt[:garuby]
ENVS = opt[:jit] ? { 'GARUBY_JIT' => '1', 'GARUBY_JIT_THRESHOLD' => (opt[:thr] || 1).to_s } : {}
OUT = opt[:out]
SRC = "#{OUT}/src"
FileUtils.mkdir_p(["#{OUT}/logs", "#{OUT}/tmp"])

oracle_rev = IO.popen([ORACLE, '-e', 'print RUBY_REVISION'], &:read)
rev = opt[:rev] ? IO.popen(['git', '-C', CRUBY_GIT, 'rev-parse', opt[:rev]], &:read).strip : oracle_rev
abort "no revision #{opt[:rev]} in #{CRUBY_GIT}" unless rev.match?(/\A\h{40}\z/)
unless File.exist?("#{SRC}/.#{rev}")
  FileUtils.rm_rf(SRC)
  FileUtils.mkdir_p(SRC)
  system("git -C '#{CRUBY_GIT}' archive #{rev} spec/ruby spec/mspec bootstraptest tool/lib | tar -x -C '#{SRC}'")
  abort "no sources of #{rev} in #{CRUBY_GIT}" unless Dir.exist?("#{SRC}/bootstraptest") && Dir.exist?("#{SRC}/spec/mspec")
  File.write("#{SRC}/.#{rev}", '')
end

LIMIT = %w[systemd-run --user --scope -q -p MemoryMax=4G -p MemorySwapMax=0 nice -n 5 timeout -s KILL]
def run(log, secs, cmd, dir, env)
  File.open(log, 'w') { |f| Process.wait(spawn(ENVS.merge(env), *LIMIT, secs.to_s, *cmd, chdir: dir, in: '/dev/null', out: f, err: f)) }
  File.binread(log)
end

# => [examples, failures + errors, detail] or nil (no count)
def spec(rel, tmp)
  FileUtils.rm_rf(tmp)
  FileUtils.mkdir_p(tmp)
  txt = run("#{OUT}/logs/#{rel.tr('/', '.')}.txt", 60, [BIN, "#{__dir__}/mspec_launch.rb", rel], "#{SRC}/spec/ruby",
            { 'MSPEC_LIB' => "#{SRC}/spec/mspec/lib", 'SPEC_TEMP_DIR' => tmp, 'RUBY_EXE' => BIN })
  n, f, e = txt[/^TALLY (\d+ \d+ \d+)/, 1]&.split&.map(&:to_i)
  n && [n, f + e, "failures #{f} errors #{e}"]
end

# bootstraptest asks `BIN -v` and passes -W0 and --disable-gems: a wrapper answers and drops them
def btest(set, tmp)
  wrap = "#{OUT}/btest_ruby.sh"
  bin = opt_bin(wrap)
  txt = run("#{OUT}/logs/btest.#{set}.txt", 1200,
            [ORACLE, 'bootstraptest/runner.rb', "--ruby=#{bin}", "--sets=#{set}", '-q', '--timeout=60', "--dir=#{tmp}.d"], SRC, {})
  FileUtils.rm_rf("#{tmp}.d")
  return [$1.to_i, 0, ''] if txt =~ /^PASS all (\d+) tests/
  txt =~ %r{FAIL (\d+)/(\d+) tests failed} ? [$2.to_i, $1.to_i, ''] : nil
end

def opt_bin(wrap)
  return BIN if BIN == ORACLE
  unless File.exist?(wrap)
    File.write(wrap, <<~SH)
      #!/bin/bash
      [ "$1" = -v ] && { echo garuby; exit 0; }
      a=(); for x in "$@"; do case $x in -W*|--disable*) ;; *) a+=("$x");; esac; done
      exec #{BIN} "${a[@]}"
    SH
    File.chmod(0o755, wrap)
  end
  wrap
end

if what == 'spec'
  names = (ARGV.empty? ? %w[language core] : ARGV).flat_map { |a|
    p = "#{SRC}/spec/ruby/#{a}"
    (File.directory?(p) ? Dir["#{p}/**/*_spec.rb"] : Dir[p]).map { |f| f.delete_prefix("#{SRC}/spec/ruby/") }
  }.uniq.sort
else
  names = ARGV.empty? ? Dir["#{SRC}/bootstraptest/test_*.rb"].map { |f| File.basename(f, '.rb').delete_prefix('test_') }.sort : ARGV
end
abort 'no tests' if names.empty?
# (an unknown --sets makes bootstraptest run everything)
names.each { |n| File.exist?("#{SRC}/bootstraptest/test_#{n}.rb") or abort "no test_#{n}.rb" } if what == 'btest'

opt_bin("#{OUT}/btest_ruby.sh") if what == 'btest'
q = Queue.new
names.each { |n| q << n }
res = {}
Array.new(opt[:jobs]) { |w|
  Thread.new do
    while (n = (q.pop(true) rescue nil))
      res[n] = what == 'spec' ? spec(n, "#{OUT}/tmp/s#{w}") : btest(n, "#{OUT}/tmp/b#{w}")
    end
  end
}.each(&:join)

File.open("#{OUT}/#{what}.tsv", 'w') do |io|
  io.puts "# #{what} of CRuby #{rev} (oracle #{oracle_rev[0, 10]}), #{BIN}#{" --jit threshold #{ENVS['GARUBY_JIT_THRESHOLD']}" if opt[:jit]}, #{Time.now}", "# file\ttests\tfailed\tdetail"
  names.each { |n| io.puts [n, *(res[n] || ['-', '-', 'NO COUNT'])].join("\t") }
end
puts format('%-24s %6s %6s %8s %8s %8s', what, 'files', 'clean', 'no count', 'tests', 'failed')
groups = names.group_by { |n| what == 'spec' ? n[%r{\A[^/]+(/[^/]+(?=/))?}] : 'bootstraptest' }
groups['TOTAL'] = names if groups.size > 1
groups.each do |g, ns|
  ok = ns.filter_map { |n| res[n] }
  puts format('%-24s %6d %6d %8d %8d %8d', g, ns.size, ok.count { |r| r[1].zero? }, ns.size - ok.size, ok.sum { _1[0] }, ok.sum { _1[1] })
end
missing = names.count { |n| res[n].nil? }
puts "UPSTREAM-END rc=#{missing.zero? ? 0 : 1}"
exit missing.zero?
