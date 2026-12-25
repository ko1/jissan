# ruby case.rb FROM TO [TEXTS]: what this Ruby does with the patterns of the seeds, a line for each.
require_relative 'gen'
from, to, texts = ARGV.map(&:to_i)
$stdout.sync = true
Regexp.timeout = 1.0
$VERBOSE = nil
md = ->(m) { m && (0...m.size).map { |i| m.byteoffset(i) } }
(from..to).each do |seed|
  g = ReGen::G.new(seed)
  src, opt = g.pattern
  begin
    re = Regexp.new(src, opt)
  rescue RegexpError => e
    puts "#{seed} #{src.inspect} #{opt} #{e.class}: #{e.message}"
    next
  end
  out = [re.names, Regexp.linear_time?(re)]
  Array.new(texts && texts > 0 ? texts : 4) { g.text }.each do |t|
    m = re.match(t)
    out << [t, md[m], re.match?(t), t.scan(re).size, t.gsub(re) { "<#{$&}>" }, md[re.match(t, t.size / 2)], t.rindex(re), t.split(re, 5), t.start_with?(re)]
  rescue Regexp::TimeoutError
    break out = ["TIMEOUT"]
  rescue StandardError => e
    out << [t, e.class, e.message]
  end
  puts "#{seed} #{src.inspect} #{opt} #{out.inspect}"
end
