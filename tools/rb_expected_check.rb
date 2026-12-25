#!/usr/bin/env ruby
# frozen_string_literal: true
# Do the .expected files of crates/garuby/tests/rb still say what CRuby prints today?  (They were made on the
# day each test was added; nothing else notices when CRuby changes.)  Runs every tests/rb/*.rb on the oracle,
# the way the cargo tests run garuby (cwd = tests/rb, stdout only), and lists the files whose stdout differs.
#   ruby tools/rb_expected_check.rb [--dir SCRATCH] [--jobs 2] [NAME..]
# A program with the line `# (expected: not from CRuby)` is left out (CRuby does not end, or is wrong, there).
# Writes nothing in the tree.  Exit status 1 if a file differs (or CRuby did not finish: 60 s a file).
require 'optparse'
require 'fileutils'
require 'tmpdir'
ORACLE = ENV['RUBY'] || "#{Dir.home}/ruby/install/master/bin/ruby"
RB = File.expand_path('../crates/garuby/tests/rb', __dir__)
opt = { jobs: 2, dir: Dir.mktmpdir('rbexp') }
OptionParser.new do |o|
  o.on('--dir D') { |v| opt[:dir] = File.expand_path(v) }
  o.on('--jobs N', Integer) { |v| opt[:jobs] = v }
end.parse!
FileUtils.mkdir_p(opt[:dir])
names = (ARGV.empty? ? Dir["#{RB}/*.rb"].map { File.basename(_1, '.rb') } : ARGV).sort
names.reject! { File.read("#{RB}/#{_1}.rb").include?("# (expected: not from CRuby)\n") }
q = Queue.new
names.each { q << _1 }
bad = {}
lock = Mutex.new
Array.new(opt[:jobs]) {
  Thread.new do
    while (n = (q.pop(true) rescue nil))
      out = "#{opt[:dir]}/#{n}.out"
      ok = system('systemd-run', '--user', '--scope', '-q', '-p', 'MemoryMax=4G', '-p', 'MemorySwapMax=0', 'nice', '-n', '5',
                  'timeout', '-s', 'KILL', '60', ORACLE, "#{n}.rb", chdir: RB, in: '/dev/null', out: out, err: "#{opt[:dir]}/#{n}.err")
      exp = "#{RB}/#{n}.expected"
      why = !File.exist?(exp) ? 'no .expected' : !ok ? 'CRuby did not end (exit status or time)' : (File.binread(out) == File.binread(exp) ? nil : 'stdout differs')
      lock.synchronize { bad[n] = why } if why
    end
  end
}.each(&:join)
puts "tests/rb expected vs #{IO.popen([ORACLE, '-e', 'print RUBY_DESCRIPTION'], &:read)}: #{names.size} files, #{bad.size} differ (outputs in #{opt[:dir]})"
bad.sort.each { |n, w| puts "DIFF #{n}: #{w}   diff #{RB}/#{n}.expected #{opt[:dir]}/#{n}.out" }
puts "RBEXP-END rc=#{bad.empty? ? 0 : 1}"
exit(bad.empty? ? 0 : 1)
