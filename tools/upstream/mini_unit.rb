# A small stand-in for test/unit and core_assertions, for the files of CRuby's test/ruby that garuby can read:
#   garuby tools/upstream/mini_unit.rb TEST.rb [/pattern/]
# Runs every test_* method, each with a limit of time (LIMIT seconds, default 60), and prints a line for each that
# failed and a count.  What runs in a process of its own (assert_separately, assert_in_out_err ...) is run by the same binary.
# The test's file is read as it is; its `require "test/unit"` and the like find nothing to do.
require "timeout"
require "tempfile"
require "tmpdir"

BIN = ENV["RUBY_EXE"] || File.readlink("/proc/self/exe")
ENV["RUBY_EXE"] = BIN
%w[test/unit rbconfig/sizeof envutil core_assertions].each { |f| $LOADED_FEATURES << "#{f}.rb" }

module Test; module Unit; end; end
class Test::Unit::AssertionFailedError < StandardError; end
class Test::Unit::PendedError < StandardError; end
module RbConfig
  SIZEOF = { "time_t" => 8, "long" => 8, "int" => 4, "void*" => 8 } unless const_defined?(:SIZEOF)
  LIMITS = { "FIXNUM_MAX" => (1 << 62) - 1, "FIXNUM_MIN" => -(1 << 62), "INT64_MIN" => -(1 << 63), "INT64_MAX" => (1 << 63) - 1, "LONG_MAX" => (1 << 63) - 1, "INT_MAX" => (1 << 31) - 1, "UINT_MAX" => (1 << 32) - 1, "ULONG_MAX" => (1 << 64) - 1 } unless const_defined?(:LIMITS)
end

module EnvUtil
  module_function

  def rubybin = BIN
  def apply_timeout_scale(t) = t
  def suppress_warning
    v, $VERBOSE = $VERBOSE, nil
    yield
  ensure
    $VERBOSE = v
  end
  def verbose_warning
    require "stringio"
    e, $stderr = $stderr, StringIO.new
    v, $VERBOSE = $VERBOSE, true
    yield $stderr
    $stderr.string
  ensure
    $stderr, $VERBOSE = e, v
  end

  def terminate(pid) = Process.kill(:KILL, pid)
  def invoke_ruby(args, input = "", *, **)
    env = args.first.is_a?(Hash) ? args.shift : {}
    ir, iw = IO.pipe
    r, w = IO.pipe
    er, ew = IO.pipe
    pid = spawn(env, BIN, *args, in: ir, out: w, err: ew)
    [ir, w, ew].each(&:close)
    return yield(iw, r, er, pid) if block_given?
    iw << input
    iw.close
    e = Thread.new { er.read }
    [r.read, e.value, Process.wait2(pid)[1]]
  end

  # => [stdout, stderr, status]; `src` is a file's text (options for the ruby are dropped but -d and -W)
  def script(args, src, timeout: 30, signal: nil)
    env = args.first.is_a?(Hash) ? args.first : {}
    pre = args.include?("-d") ? "$DEBUG = true\n" : ""
    o, e = Tempfile.new("o"), Tempfile.new("e")
    f = File.join(Dir.tmpdir, "mini_unit_#{$$}_#{rand(1 << 40)}.rb")
    File.write(f, pre + src)
    # (of the options only what garuby has: -W1 and the like are dropped)
    pid = spawn(env, BIN, *args.grep(/\A-[rI]./), f, in: File::NULL, out: o.path, err: e.path)
    w = Process.detach(pid)
    unless w.join(timeout)
      Process.kill(signal || :KILL, pid)
      w.join(2) or (Process.kill(:KILL, pid); w.join)
    end
    [File.read(o.path), File.read(e.path), w.value]
  ensure
    File.unlink(f) if f && File.exist?(f)
  end
end

class Test::Unit::TestCase
  Fail = Test::Unit::AssertionFailedError
  attr_reader :count
  def setup = nil
  def teardown = nil
  def __msg(m, d) = (m = m.call if m.is_a?(Proc)) || m ? "#{m}: #{d}" : d
  def flunk(m = "flunked") = raise(Fail, m)
  def assert(x, m = nil) = x ? true : raise(Fail, __msg(m, "#{x.inspect} is not true"))
  alias assert_true assert
  def refute(x, m = nil) = assert(!x, m)
  alias assert_not refute
  alias assert_false refute
  def assert_equal(a, b, m = nil) = a == b || raise(Fail, __msg(m, "expected #{a.inspect}, got #{b.inspect}"))
  def assert_not_equal(a, b, m = nil) = a != b || raise(Fail, __msg(m, "#{a.inspect} is what it should not be"))
  def assert_same(a, b, m = nil) = a.equal?(b) || raise(Fail, __msg(m, "expected the same as #{a.inspect}, got #{b.inspect}"))
  def assert_not_same(a, b, m = nil) = !a.equal?(b) || raise(Fail, __msg(m, "the same"))
  def assert_nil(x, m = nil) = x.nil? || raise(Fail, __msg(m, "#{x.inspect} is not nil"))
  def assert_not_nil(x, m = nil) = !x.nil? || raise(Fail, __msg(m, "nil"))
  def assert_include(c, x, m = nil) = c.include?(x) || raise(Fail, __msg(m, "#{c.inspect} has no #{x.inspect}"))
  def assert_not_include(c, x, m = nil) = !c.include?(x) || raise(Fail, __msg(m, "#{c.inspect} has #{x.inspect}"))
  def assert_kind_of(k, x, m = nil) = k === x || raise(Fail, __msg(m, "#{x.inspect} is no #{k}"))
  def assert_instance_of(k, x, m = nil) = x.instance_of?(k) || raise(Fail, __msg(m, "#{x.inspect} is no #{k}"))
  def assert_empty(x, m = nil) = x.empty? || raise(Fail, __msg(m, "#{x.inspect} is not empty"))
  def assert_respond_to(x, n, m = nil) = x.respond_to?(n) || raise(Fail, __msg(m, "#{x.inspect} has no #{n}"))
  def assert_predicate(x, n, m = nil) = x.__send__(n) || raise(Fail, __msg(m, "#{x.inspect}.#{n} is not true"))
  def assert_not_predicate(x, n, m = nil) = !x.__send__(n) || raise(Fail, __msg(m, "#{x.inspect}.#{n} is true"))
  def assert_operator(a, op, b, m = nil) = a.__send__(op, b) || raise(Fail, __msg(m, "#{a.inspect} #{op} #{b.inspect} is not true"))
  def assert_in_delta(a, b, d = 0.001, m = nil) = (a - b).abs <= d || raise(Fail, __msg(m, "#{a} and #{b} are more than #{d} apart"))
  def assert_match(re, s, m = nil) = re.match(s) || raise(Fail, __msg(m, "#{s.inspect} does not match #{re.inspect}"))
  def assert_no_match(re, s, m = nil) = !re.match?(s) || raise(Fail, __msg(m, "#{s.inspect} matches #{re.inspect}"))
  def assert_nothing_raised(*) = yield
  def all_assertions_foreach(m = nil, *xs, &b) = xs.each(&b)
  def all_assertions(m = nil) = yield(Class.new { def self.for(_) = yield })
  def assert_raise(*ks)
    m = ks.pop if ks.last.is_a?(String)
    ks = [StandardError] if ks.empty?
    begin
      yield
    rescue *ks.grep(Module) => e
      return e
    rescue Exception => e
      raise Fail, __msg(m, "expected #{ks.inspect}, got #{e.class}: #{e.message}")
    end
    raise Fail, __msg(m, "#{ks.inspect} expected, nothing raised")
  end
  def assert_raise_with_message(k, text, m = nil, &b)
    e = assert_raise(k, &b)
    text === e.message or raise Fail, __msg(m, "expected #{text.inspect}, got #{e.message.inspect}")
    e
  end
  def assert_warning(re, m = nil, &b) = assert_match(re, EnvUtil.verbose_warning(&b), m)
  def assert_warn(re, m = nil)
    require "stringio"
    e, $stderr = $stderr, StringIO.new
    yield
    assert_match(re, $stderr.string, m)
  ensure
    $stderr = e
  end
  def assert_not_send(a, m = nil) = !a[0].__send__(*a[1..]) || raise(Fail, __msg(m, "#{a.inspect} is true"))
  def assert_send(a, m = nil) = a[0].__send__(*a[1..]) || raise(Fail, __msg(m, "#{a.inspect} is not true"))
  def assert_join_threads(ths, m = nil) = ths.each(&:join)
  def assert_output_lines(want, got, m, what)
    case want
    when Regexp then assert_match(want, got, m || what)
    when nil then nil
    else assert_equal(want, got.lines.map(&:chomp), m || what)
    end
  end
  def pend(m = nil) = raise(Test::Unit::PendedError, m.to_s)
  alias omit pend
  def omit_if(c, m = nil) = c && omit(m)

  def assert_in_out_err(args, src, out = [], err = [], m = nil, signal: nil, timeout: 30, **)
    o, e, st = EnvUtil.script(args, src, timeout: timeout, signal: signal)
    if block_given?
      yield o.lines.map(&:chomp), e.lines.map(&:chomp), st
    else
      assert_output_lines(out, o, m, "stdout (stderr #{e[0, 300].inspect})")
      assert_output_lines(err, e, m, "stderr")
    end
  end
  def assert_separately(args, src, m = nil, timeout: 30, **)
    o, e, st = EnvUtil.script(args, "load #{__FILE__.dump}\ninclude Test::Unit::TestCase::Top\n" + src, timeout: timeout)
    st.success? or raise Fail, __msg(m, "#{st.inspect}: #{(e + o)[0, 600]}")
  end
  def assert_ruby_status(args, src, m = nil, timeout: 30, **)
    o, e, st = EnvUtil.script(args, src, timeout: timeout)
    st.success? or raise Fail, __msg(m, "#{st.inspect}: #{(e + o)[0, 600]}")
  end
  def assert_normal_exit(src, m = nil, timeout: 30, timeout_error: Fail, **)
    t = Process.clock_gettime(Process::CLOCK_MONOTONIC)
    _, e, st = EnvUtil.script([], src, timeout: timeout)
    return if timeout_error.nil? && Process.clock_gettime(Process::CLOCK_MONOTONIC) - t >= timeout
    st.signaled? and raise Fail, __msg(m, "#{st.inspect}: #{e[0, 600]}")
  end
  # The assertions at the top level of a script.
  module Top
    T = Test::Unit::TestCase.allocate
    T.class.public_instance_methods(false).grep(/\Aassert|\Apend|\Aomit|\Aflunk/).each { |n| define_method(n) { |*a, **k, &b| T.__send__(n, *a, **k, &b) } }
  end

  def self.inherited(c)
    (@@all ||= []) << c
    super
  end
  def self.all = @@all || []
end

if $0 == __FILE__
  $stdout.sync = true
  load ARGV[0]
  pat = ARGV[1] && Regexp.new(ARGV[1].delete_prefix("/").delete_suffix("/"))
  n = bad = pended = 0
  Test::Unit::TestCase.all.each do |c|
    c.public_instance_methods(false).grep(/\Atest_/).sort.each do |t|
      next if pat && !pat.match?(t.to_s)
      n += 1
      begin
        Timeout.timeout(Integer(ENV["LIMIT"] || 60)) do
          x = c.allocate
          begin
            x.setup
            x.__send__(t)
          ensure
            x.teardown
          end
        end
      rescue Test::Unit::PendedError => e
        pended += 1
      rescue Exception => e
        bad += 1
        puts "BAD #{c}##{t}: #{e.class}: #{e.message[0, 700]}", e.backtrace&.grep(/#{Regexp.escape(File.basename(ARGV[0]))}/)&.first
      end
    end
  end
  puts "TALLY #{n} tests, #{bad} bad, #{pended} omitted"
  exit! bad == 0
end
