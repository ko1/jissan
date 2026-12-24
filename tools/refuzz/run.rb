# Random regexps against CRuby:
#   ruby tools/refuzz/run.rb --garuby BIN --out DIR [--case case|growth|memo] [--ruby BIN] [--texts N] [--show N] FROM TO
# Each seed is a pattern (gen.rb) that both Rubies match with a few texts in the ways of case.rb: positions of the groups,
# match?, scan, gsub, rindex, split, linear_time?, the errors.  500 seeds a process; one that ends early (a crash, the
# memory or time limit) is run again from the seed after the bad one.  Writes DIR/diff.txt; exit 1 if there is a difference
# that known.txt has no reason for.  With GARUBY_RE_MEMO=1 in the environment garuby remembers failures from the first on
# (docs/regexp.md 3): run both.
#   --case growth (growth.rb): about time: long texts, with a timeout.
#   --case memo (memo.rb): garuby as it is and with GARUBY_RE_MEMO=1 against garuby that remembers nothing.  CRuby's match
#   cache has a mistake of its own there (docs/regexp.md 5): how many it has different is said only.
require 'open3'
o = { 'ruby' => ENV['RUBY'] || "#{Dir.home}/ruby/install/master/bin/ruby", 'texts' => '4', 'show' => '10', 'case' => 'case' }
o[ARGV.shift[2..]] = ARGV.shift while ARGV[0]&.start_with?('--')
from, to = ARGV.map(&:to_i)
abort File.read(__FILE__)[/\A(#.*\n)+/] unless o['garuby'] && o['out'] && to
Dir.mkdir(o['out']) unless Dir.exist?(o['out'])
known = File.readlines("#{__dir__}/known.txt", chomp: true).grep_v(/^#|^$/).map { |l| Regexp.new(l.split("\t")[0]) }

run = lambda do |bin, a, b, env = {}|
  lines = {}
  while a <= b
    out, _err, st = Open3.capture3(env, 'systemd-run', '--user', '--scope', '-q', '-p', 'MemoryMax=2G', '-p', 'MemorySwapMax=0', 'timeout', '-s', 'KILL', '180', bin, "#{__dir__}/#{o['case']}.rb", a.to_s, b.to_s, o['texts'], binmode: true)
    out.each_line(chomp: true) { |l| lines[l.to_i] = l if l =~ /\A\d+ / && l.end_with?(']', '/', 'x', 'm', 'i') }
    break if st.success?
    last = lines.keys.select { |k| k >= a }.max || a - 1
    lines[last + 1] = "#{last + 1} ENDED #{st.termsig || st.exitstatus}"
    a = last + 2
  end
  lines
end
bad = same = errors = skipped = cruby = 0
File.open("#{o['out']}/diff.txt", 'w') do |f|
  from.step(to, 500) do |a|
    b = [a + 499, to].min
    memo = o['case'] == 'memo'
    x = memo ? run[o['garuby'], a, b, { 'GARUBY_RE_MEMO' => '0' }] : run[o['ruby'], a, b]
    ys = memo ? { 'G' => run[o['garuby'], a, b, { 'GARUBY_RE_MEMO' => nil }], 'M' => run[o['garuby'], a, b, { 'GARUBY_RE_MEMO' => '1' }] } : { 'G' => run[o['garuby'], a, b] }
    c = run[o['ruby'], a, b] if memo
    (a..b).each do |s|
      cruby += 1 if memo && c[s] != x[s]
      if ys.values.all? { |y| y[s] == x[s] }
        same += 1
        errors += 1 if x[s] =~ /RegexpError:/
      elsif x[s] =~ /ENDED|TIMEOUT/ || memo && ys.values.all? { |y| y[s] == x[s] || y[s] =~ /TIMEOUT/ }
        # (the patterns of memo.rb are at the edge of its time limit: which side of it depends on the load)
        skipped += 1
      elsif known.any? { |k| k.match?(x[s].to_s) }
        skipped += 1
      else
        bad += 1
        text = ["#{memo ? '0' : 'C'} #{x[s]}", *ys.map { |k, y| "#{k} #{y[s]}" }, '']
        f.puts text
        puts text if bad <= o['show'].to_i
      end
    end
    f.flush
  end
end
puts "refuzz: seeds #{from}..#{to}: #{same} the same (#{errors} of them errors), #{bad} different, #{skipped} known or not run by #{o['case'] == 'memo' ? 'the plain one' : 'CRuby'}#{"; CRuby differs in #{cruby}" if o['case'] == 'memo'}"
exit bad == 0 ? 0 : 1
