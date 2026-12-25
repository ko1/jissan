# odd_args.rb CLASS METHOD: calls one built-in method with objects whose conversions, `hash`, `eql?`, `==`, `<=>` and blocks
# return the wrong thing, raise, or change the receiver, and prints what comes of each call.  For CRuby to say what is right,
# and that nothing ends the process (tools/jitfuzz/odd_args.sh runs every method).  `odd_args.rb list` prints CLASS METHOD of
# the running Ruby.  To add a class: a row of KINDS.
require "set"
require "tmpdir"
$VERBOSE = nil
# not called: they end or stop the process, read a terminal, wait, or print what is of the run
SKIP = %i[instance_eval instance_exec object_id __id__ display method_missing inspect to_s hash ruby2_keywords_hash
  exit exit! abort at_exit fork exec spawn system ` sleep gets readline readlines binding irb rand srand random_number trap syscall caller caller_locations
  load require require_relative autoload select test open warn puts print p pp putc printf raise fail throw loop set_trace_func trace_var untrace_var eval
  sample shuffle shuffle! cycle permutation combination product repeated_permutation repeated_combination
  reopen close close_read close_write wait wait_readable wait_writable wait_priority pread read readpartial read_nonblock sysread getc getch each_char each_byte getbyte readchar readbyte readline each_line
  crypt autoclose= fcntl ioctl pathconf pid tty? isatty fileno to_i atime ctime mtime birthtime chmod chown flock lstat stat to_path path advise fdatasync fsync
  instance_variables methods singleton_methods public_methods private_methods protected_methods __method__ __dir__ __callee__ local_variables global_variables block_given? gem gem_original_require proc lambda]
# (without an end, in CRuby too)
ENDLESS = {"RangeS" => %i[% step], "Bignum" => %i[times], "RangeE" => %i[bsearch count each minmax step %]}
St = Struct.new(:a, :b)
class Cmp; include Comparable; attr_reader :n; def initialize(n) = @n = n; def <=>(o) = Cmp === o ? n <=> o.n : (o <=> 1); end
class Enu; include Enumerable; attr_accessor :a; def initialize(a) = @a = a; def each(&b) = (@a.each(&b); self); end
# name: [whose methods, a receiver, {name: how the receiver changes in the middle}]
KINDS = {
  "Hash" => [Hash, -> { h = {a: 1, 2 => :b, "s" => [3]}; h[Odd.new("in", 7)] = 4; h },
    {clear: ->(x) { x.clear }, grow: ->(x) { 30.times { |i| x["g#{i}"] = i } }, freeze: ->(x) { x.freeze }, replace: ->(x) { x.replace({z: 1}) }, ident: ->(x) { x.compare_by_identity }}],
  "Set" => [Set, -> { s = Set[1, :a, "s"]; s << Odd.new("in", 7); s },
    {clear: ->(x) { x.clear }, grow: ->(x) { 30.times { |i| x << "g#{i}" } }, freeze: ->(x) { x.freeze }, replace: ->(x) { x.replace([:z]) }, ident: ->(x) { x.compare_by_identity }}],
  "Array" => [Array, -> { [3, Odd.new("in", 7), :a, "s", [1, 2], nil, Odd.new("in", 7)] },
    {clear: ->(x) { x.clear }, grow: ->(x) { 30.times { |i| x << i } }, freeze: ->(x) { x.freeze }, replace: ->(x) { x.replace([9]) }, pop: ->(x) { x.pop(3) }}],
  "String" => [String, -> { +"ab1 あz" }, {clear: ->(x) { x.clear }, grow: ->(x) { x << "g" * 100 }, freeze: ->(x) { x.freeze }, replace: ->(x) { x.replace("q") }, enc: ->(x) { x.force_encoding("BINARY") }}],
  "Symbol" => [Symbol, -> { :ab1 }, {}],
  "Integer" => [Integer, -> { 12 }, {}],
  "Bignum" => [Integer, -> { 2**70 + 1 }, {}],
  "Float" => [Float, -> { 2.5 }, {}],
  "Range" => [Range, -> { 1..4 }, {}],
  "RangeS" => [Range, -> { "a".."d" }, {}],
  "RangeE" => [Range, -> { (1..) }, {}],
  "Struct" => [Struct, -> { St.new(1, [2]) }, {freeze: ->(x) { x.freeze }, set: ->(x) { x.a = nil }}],
  "Comparable" => [Comparable, -> { Cmp.new(3) }, {}],
  "Enumerable" => [Enumerable, -> { Enu.new([3, 1, [2, 3], Odd.new("in", 7)]) }, {clear: ->(x) { x.a.clear }, grow: ->(x) { 30.times { |i| x.a << i } }}],
  "Time" => [Time, -> { Time.at(5, 7, :nsec).utc }, {local: ->(x) { x.localtime("+09:00") }}],
  "Regexp" => [Regexp, -> { /(a)(?<n>b)?/ }, {}],
  "MatchData" => [MatchData, -> { "xab1".match(/(?<m>a)(?<n>b)?(?<o>q)?/) }, {}],
  "Proc" => [Proc, -> { proc { |a, b = 2, *c, k: 1| [a, b, c, k] } }, {}],
  "Kernel" => [Kernel, -> { Object.new }, {freeze: ->(x) { x.freeze }}],
  "File" => [IO, -> { f = File.open(File.join($dir ||= Dir.mktmpdir("odd"), "f"), "w+"); f.write("ab\ncd\n"); f.rewind; f }, {close: ->(x) { x.close }}],
}
SELF = {"Hash" => %i[[] new], "Array" => %i[[] new try_convert], "Set" => %i[[] new], "String" => %i[new try_convert], "Integer" => %i[sqrt try_convert], "Range" => %i[new], "Struct" => %i[new],
  "Time" => %i[at new utc local], "Regexp" => %i[new union escape try_convert linear_time?], "Proc" => %i[new], "Kernel" => %i[Integer Float String Array Hash Rational Complex format catch]}
if ARGV[0] == "list"
  KINDS.each do |n, (c, make, _)|
    # (the program's own objects too: what the class has of its own, or its module)
    c.instance_methods(false).sort.each { |m| puts "#{n} #{m}" unless SKIP.include?(m) || m.start_with?("__") || ENDLESS[n]&.include?(m) }
    Enumerable.instance_methods.sort.each { |m| puts "#{n} #{m}" unless SKIP.include?(m) || c.instance_methods(false).include?(m) } if n == "Array" || n == "Range"
    SELF[n]&.each { |m| puts "#{n} self.#{m}" }
  end
  exit
end
class Boom < StandardError; end
$act = nil
# An object that is asked: does `$act` (once), then gives `r`, or raises for :boom, or gives itself for :self.
class Odd
  ASKED = %i[to_hash to_ary to_a to_str to_int to_i to_f to_r to_c to_s to_sym to_path to_proc to_set to_h hash eql? == === =~ <=> coerce succ call each size begin end exclude_end?]
  def self.new(name, r, only = nil)
    k = only ? "Odd#{ASKED.index(only)}" : "OddAll"
    c = Object.const_defined?(k) ? Object.const_get(k) : Object.const_set(k, Class.new(self) { (only ? [only] : ASKED).each { |m| define_method(m) { |*, **, &_| __go } } })
    c.allocate.__set(name, r)
  end
  def __set(name, r) = (@name, @r = name, r; self)
  def __go
    a = $act
    $act = nil
    a&.call
    raise Boom, "boom" if @r == :boom
    @r == :self ? self : @r
  end
  def inspect = "Odd(#{@name})"
end
vals = {nil: nil, int: 1, big: 2**70, neg: -(2**70), str: "x", ary: [1], ary3: [1, 2, 3], hash: {a: 1}, boom: :boom, self: :self, true: true, float: Float::NAN}
ODD = vals.map { |n, r| [n, r] } 
def show(x, d = 0)
  return "deep" if d > 3
  case x
  when Odd then x.inspect
  when Hash then "{" + x.size.to_s + ":" + x.keys.first(6).map { |k| show(k, d + 1) + "=>" + show(x[k], d + 1) }.join(",") + "}"
  when Array then "[" + x.size.to_s + ":" + x.first(8).map { |e| show(e, d + 1) }.join(",") + "]"
  when Set then "Set(" + x.size.to_s + ":" + x.to_a.first(6).map { |e| show(e, d + 1) }.join(",") + ")"
  when String, Symbol, Numeric, nil, true, false, Range, Regexp, MatchData then x.inspect[0, 60]
  when Time then x.utc.strftime("T%s.%N")
  when Struct then "St(" + x.to_a.map { |e| show(e, d + 1) }.join(",") + ")"
  when Cmp then "Cmp"
  when Enu then "Enu" + show(x.a, d + 1)
  else x.class.name.to_s
  end
rescue StandardError => e
  "show:#{e.class}"
end
cls, meth = ARGV
recv = meth.start_with?("self.")
m = meth.delete_prefix("self.").to_sym
one = ->(label, make, args, blk) {
  x = make.call
  $x = x
  r = begin
    y = blk ? x.__send__(m, *args.call(x), &blk.call(x)) : x.__send__(m, *args.call(x))
    show(Enumerator === y ? (y.first(3) rescue $!.class) : y)
  rescue StandardError, SystemStackError, NotImplementedError, NoMemoryError, UncaughtThrowError => e
    "#{e.class}: #{e.message.gsub($dir || "\0", "DIR").gsub(/0x\h+/, "0x")[0, 90]}"
  end
  $act = nil
  puts "#{cls}##{meth} #{label}: #{r} | #{recv ? "" : show(x)}"
}
klass, make, change = KINDS.fetch(cls)
make = -> { klass } if recv
at_exit { require "fileutils"; FileUtils.remove_entry($dir) } if cls == "File"
one.("none", make, ->(_) { [] }, nil)
one.("none{}", make, ->(_) { [] }, ->(_) { proc { |*a| a.size } })
ODD.each do |n, r|
  one.("odd-#{n}", make, ->(_) { [Odd.new(n, r)] }, nil)
  one.("odd-#{n}{}", make, ->(_) { [Odd.new(n, r)] }, ->(_) { proc { Odd.new(n, r) } })
  one.("plain-#{n}", make, ->(_) { [r] }, nil)
  one.("2-odd-#{n}", make, ->(_) { [r, Odd.new(n, r)] }, nil)
  one.("{odd-#{n}}", make, ->(_) { [] }, ->(_) { proc { Odd.new(n, r) } })
  one.("in-ary-#{n}", make, ->(_) { [[Odd.new(n, r, :hash), Odd.new(n, r, :eql?), Odd.new(n, r, :==)]] }, nil)
  one.("in-hash-#{n}", make, ->(_) { [{1 => Odd.new(n, r, :==), Odd.new(n, 7, :hash) => 2}] }, nil)
end
unless recv
  one.("same", make, ->(_) { [make.call] }, nil)
  change.each do |n, ch|
    one.("ch-#{n}-same", make, ->(x) { $act = -> { ch.(x) }; [make.call] }, nil)
    one.("ch-#{n}-in", make, ->(x) { $act = -> { ch.(x) }; [[make.call, x]] }, nil)
    one.("ch-#{n}-none", make, ->(x) { $act = -> { ch.(x) }; [] }, nil)
    [7, true, {q: 1}, [1, 2], 1].each_with_index do |r, i|
      one.("ch-#{n}-#{i}", make, ->(x) { $act = -> { ch.(x) }; [Odd.new(n, r)] }, nil)
      one.("ch-#{n}-#{i}{}", make, ->(x) { $act = -> { ch.(x) }; [Odd.new(n, r)] }, ->(x) { proc { |*a| r } })
    end
    one.("{ch-#{n}}", make, ->(_) { [] }, ->(x) { d = false; proc { |*a| d ? 1 : (d = true; ch.(x); true) } })
    one.("{ch-#{n}}h", make, ->(_) { [{a: 5, zz: 6, 2 => 7}] }, ->(x) { d = false; proc { |*a| d ? 1 : (d = true; ch.(x); 5) } })
    one.("{ch-#{n}}1", make, ->(_) { [2] }, ->(x) { d = false; proc { |*a| d ? 1 : (d = true; ch.(x); 5) } })
  end
end
