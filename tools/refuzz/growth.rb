# ruby growth.rb FROM TO: the patterns of the seeds that have `linear_time?`, with `%\d` after them, on texts of 100,000
# characters that repeat a few and end in `%!`, with a timeout (run.rb --case growth).  So all fail at the very end, and one that goes over its text again from each place is a TIMEOUT, which case.rb cannot see.
require_relative 'gen'
from, to = ARGV.map(&:to_i)
$stdout.sync = true
$VERBOSE = nil
Regexp.timeout = 1.0
(from..to).each do |seed|
  g = ReGen::G.new(seed)
  src, opt = g.pattern
  begin
    re = Regexp.new("(?:#{src})%\\d", opt)
  rescue RegexpError
    next puts("#{seed} [error]")
  end
  next puts("#{seed} [not linear]") unless Regexp.linear_time?(re)
  out = Array.new(3) do
    unit = g.text[0, g.pick([1, 1, 2, 3, 5])]
    unit = "a" if unit.empty?
    t = unit * (100_000 / unit.size) + g.pick(["", "!", "c", "b", g.text]) + "%!"
    begin
      m = re.match(t)
      [unit, m && m.byteoffset(0)]
    rescue Regexp::TimeoutError
      break ["TIMEOUT", unit]
    end
  end
  puts "#{seed} #{src.inspect} #{opt} #{out.inspect}"
end
