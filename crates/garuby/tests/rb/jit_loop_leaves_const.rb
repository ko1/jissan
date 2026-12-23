# A local set to a literal in a loop and read only after it: every exit of the loop's own body
# (OSR) gives its register that literal, not only the exit at the loop's end (jitfuzz 1300218).
# The exit is at `$g + a`, once the sum is no Fixnum; as each turn begins in machine code, the
# interpreter never does `k = 7` itself.
#   actual (before the fix, --jit, threshold 30):  after 19: 3 (what k was before the loop), ... after 22: 3
#   expected:                                      no line of `after`
def after(a, *r)
  k = 3
  case k
  when Numeric
    i = 0
    begin
      i += 1
      k = 7
      $g = $g + a
    end while i < 26
    j = 0
    while j < 2
      break if k % -2
    end
  end
  k
end

def once(a, n)
  k = [n]
  i = 0
  while i < n
    i += 1
    k = :set
    $g = $g + a
  end
  k
end

# two loops, the literals read in a handler and by the second loop's code
def handled(a, n)
  k = l = a
  i = 0
  begin
    while i < n
      i += 1
      k = nil
      l = 2.5
      $g = $g + a
    end
    while i < 2 * n
      i += 1
      k = :two
      $g = $g + a
      raise "at #{i}" if i == n + 1 && l == 2.5 && a == 3
    end
  rescue RuntimeError, TypeError, NoMethodError => e
    return [k, l, e.class]
  end
  [k, l]
end

$g = 0
31.times { |n| (r = after(9007199254740993)) == 7 or puts "after #{n}: #{r.inspect}" }
[1, 0.5].each do |a|
  $g = 0
  40.times do |n|
    $g = [0, 1.5, 2**62, nil][n % 4] if n > 20
    r = once(a, 5) rescue r = :raised
    puts "once #{n}: #{r.inspect}" if n > 17
  end
end
$g = 0
40.times do |n|
  $g = [0, 1.5, 2**62, nil][n % 4] if n > 15
  r = handled(n % 7, 4)
  puts "handled #{n}: #{r.inspect}" if n > 13
end
