# Runs garuby on each rubyharness file (t/hand, t/syntax) and tallies why it stops: the first error line, normalized.  Usage: ruby tools/why.rb [garuby]
require 'open3'
require 'etc'
GARUBY = ARGV[0] || File.expand_path('../target/release/garuby', __dir__)
# `timeout --help` exits 0, so a stray option would tally every file as ok
abort "usage: ruby tools/why.rb [garuby]  (#{GARUBY}: not an executable)" if GARUBY.start_with?('-') || !File.executable?(GARUBY)
files = Dir.glob(File.expand_path('~/ruby/rubyharness/t/{hand,syntax}/**/*.rb')).sort
q = Queue.new
files.each { |f| q << f }
res = {}
m = Mutex.new
Array.new(Integer(ENV.fetch("JOBS", "2"))) {
  Thread.new {
    while (f = (q.pop(true) rescue nil))
      out, err, st = Open3.capture3('timeout', '15', GARUBY, f)
      line = err.lines.find { |l| l =~ /not supported yet|Error|error|panicked/ } || (st.success? ? 'ok' : "exit #{st.exitstatus}")
      line = line.sub(/^[^:]*:\d+: /, '').sub(/^\S+\.rb: /, '').strip
      line = line.sub(/undefined method '([^']+)' for .*/, 'undefined method \1').sub(/uninitialized constant (\S+)/, 'uninitialized constant \1')
      m.synchronize { res[f] = line }
    end
  }
}.each(&:join)
tally = res.values.tally.sort_by { -_2 }
puts "files: #{files.size}"
tally.first(60).each { |k, n| printf "%5d  %s\n", n, k[0, 150] }
File.write(ENV['WHY_TSV'] || 'why.tsv', res.map { |f, l| "#{File.basename(f)}\t#{l}" }.join("\n") + "\n")
