# Loops of the core's own Ruby that do not end: other Threads run, and a kill, an exception or a Timeout ends them.
require "timeout"
require "stringio"
{
  enum_next: -> { e = (1..).each; loop { e.next } },
  lazy: -> { (1..).lazy.select { false }.first(1) },
  sum: -> { (1..).each_entry.sum },
  find: -> { Enumerator.new { |y| loop { y << 1 } }.find { false } },
  produce: -> { Enumerator.produce(1) { 1 }.find_index(2) },
  hash_update: -> { h = {}; loop { h.update({ a: 1 }) } },
  set_merge: -> { Set.new([1].cycle) },
}.each do |name, f|
  t = Thread.new { f.call }
  t.report_on_exception = false
  sleep 0.001
  how = name.size.odd? ? t.kill : t.raise(IOError, "sent")
  r = begin; t.join(20) ? :ended : :LIVES; rescue IOError => e; e.message; end
  puts "#{name}: #{r} #{begin; Timeout.timeout(0.02) { f.call }; rescue Timeout::Error; "timeout"; end}"
end

# methods that change their receiver in several steps: nobody sees them half done
io = StringIO.new
s = "abc" * 5
set = Set[1, 2, 3]
want = set.hash
h = {}
odd = 0
3.times.map { |w|
  Thread.new do
    400.times do |i|
      io.write("ab", "c")
      s.reverse!
      odd += 1 if set.hash != want
      h.update({ [w, i] => 1 }, { [w, i, 0] => 2 })
      Thread.pass if i % 50 == 0
    end
  end
}.each(&:join)
p io.string.size, io.string.scan("abc").size, s, odd, h.size
