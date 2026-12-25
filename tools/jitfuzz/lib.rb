# frozen_string_literal: true
# jitfuzz: running one program under CRuby and the modes of garuby, and classifying the result.
require 'fileutils'
require_relative 'gen'

module JitFuzz
  Res = Struct.new(:status, :out, :err, :time) do
    def crash? = status.start_with?('signal') || status == 'exit 101' || status == 'exit 134' || err.include?('panicked at')
    def timeout? = status == 'timeout' || status == 'memory'
    def same?(o) = status == o.status && out == o.out && err == o.err
  end

  # (with every JIT mode: the check of the exits against the ops, a panic if it fails)
  # name => [environment, arguments, the mode it is compared with]
  MODES = {
    'interp' => [{}, [], nil],
    'noopt' => [{ 'GARUBY_NO_OPT' => '1' }, [], 'interp'],
    # the bodies of methods compiled when they are read, not at the first call (docs/lazy-compile.md)
    'eager' => [{ 'GARUBY_EAGER_COMPILE' => '1' }, [], 'interp'],
    'jit1-eager' => [{ 'GARUBY_JIT_THRESHOLD' => '1', 'GARUBY_EAGER_COMPILE' => '1' }, ['--jit'], 'interp'],
    'jit' => [{}, ['--jit'], 'interp'],
    # a body compiled with a short profile: what the sites saw in 2 calls
    'jit3' => [{ 'GARUBY_JIT_THRESHOLD' => '3' }, ['--jit'], 'interp'],
    'jit1' => [{ 'GARUBY_JIT_THRESHOLD' => '1' }, ['--jit'], 'interp'],
    'jit-exit' => [{ 'GARUBY_JIT_EXIT_STRESS' => '3' }, ['--jit'], 'interp'],
    'jit1-exit' => [{ 'GARUBY_JIT_THRESHOLD' => '1', 'GARUBY_JIT_EXIT_STRESS' => '2' }, ['--jit'], 'interp'],
    'jit1-noopt' => [{ 'GARUBY_JIT_THRESHOLD' => '1', 'GARUBY_NO_OPT' => '1' }, ['--jit'], 'noopt'],
    # an interrupt at every N-th check, with a handler that collects, adds and removes methods and
    # redefines an operator for a moment (int_handler.rb; docs/interrupts.md)
    'int' => [{ 'GARUBY_INT_STRESS' => '7' }, ['-r', "#{__dir__}/int_handler.rb"], 'interp'],
    'jit-int' => [{ 'GARUBY_INT_STRESS' => '31' }, ['--jit', '-r', "#{__dir__}/int_handler.rb"], 'interp'],
    'jit3-int' => [{ 'GARUBY_JIT_THRESHOLD' => '3', 'GARUBY_INT_STRESS' => '5' }, ['--jit', '-r', "#{__dir__}/int_handler.rb"], 'interp'],
    'jit1-int' => [{ 'GARUBY_JIT_THRESHOLD' => '1', 'GARUBY_INT_STRESS' => '2' }, ['--jit'], 'interp'],
    'jit1-gc' => [{ 'GARUBY_JIT_THRESHOLD' => '1', 'GARUBY_GC_STRESS' => '1', 'GARUBY_GC_QUIET' => '1' }, ['--jit'], 'gc'],
    # does each variable keep its object (locals.rs, a panic if not)
    'locals' => [{ 'GARUBY_CHECK_LOCALS' => '1', 'GARUBY_GC_STRESS' => '3', 'GARUBY_GC_QUIET' => '1' }, [], 'interp'],
    # run only when jit1-gc differs from interp
    'gc' => [{ 'GARUBY_GC_STRESS' => '1', 'GARUBY_GC_QUIET' => '1' }, [], 'interp'],
  }.each { |_, (env, args)| env['GARUBY_JIT_CHECK'] = '1' if args.include?('--jit') }.freeze
  CLEAR = %w[GARUBY_JIT GARUBY_JIT_THRESHOLD GARUBY_JIT_EXIT_STRESS GARUBY_JIT_EXIT_LIMIT GARUBY_JIT_STATS GARUBY_JIT_CHECK
             GARUBY_NO_OPT GARUBY_INT_STRESS GARUBY_JIT_POLL GARUBY_GC_STRESS GARUBY_GC_QUIET GARUBY_CHECK_LOCALS GARUBY_EAGER_COMPILE RUBYOPT RUBYLIB].freeze

  class Runner
    attr_reader :ruby, :garuby
    attr_accessor :timeout

    def initialize(garuby:, ruby: File.expand_path('~/ruby/install/master/bin/ruby'), timeout: 10, mem_mb: 1024)
      @garuby = File.expand_path(garuby)
      @ruby = ruby
      @timeout = timeout
      @mem = mem_mb * 1024 * 1024
      [@garuby, @ruby].each { |x| File.executable?(x) or abort("jitfuzz: #{x} is not executable") }
    end

    # run `cmd t.rb` in dir; the program is dir/t.rb
    def exec(dir, env, cmd, tag)
      out = File.join(dir, "#{tag}.out")
      err = File.join(dir, "#{tag}.err")
      full = CLEAR.to_h { |k| [k, nil] }.merge(env)
      pid = Process.spawn(full, *cmd, 't.rb', chdir: dir, in: File::NULL, out: out, err: err, pgroup: true,
                          rlimit_core: 0, rlimit_fsize: 64 << 20)
      t0 = Process.clock_gettime(Process::CLOCK_MONOTONIC)
      deadline = t0 + @timeout
      st = nil
      n = 0
      until (_, st = Process.wait2(pid, Process::WNOHANG))
        why = if Process.clock_gettime(Process::CLOCK_MONOTONIC) > deadline then 'timeout'
              elsif (n += 1) % 16 == 0 && rss(pid) > @mem then 'memory'
              end
        if why
          Process.kill(:KILL, pid)
          Process.wait(pid)
          return Res.new(why, norm_out(File.binread(out)), norm_err(File.binread(err)), @timeout)
        end
        sleep 0.003
      end
      status = st.signaled? ? "signal #{st.termsig}" : "exit #{st.exitstatus}"
      Res.new(status, norm_out(File.binread(out)), norm_err(File.binread(err)), Process.clock_gettime(Process::CLOCK_MONOTONIC) - t0)
    end

    # resident bytes; not an address-space limit: garuby's fibers reserve 32 MiB each
    def rss(pid) = File.read("/proc/#{pid}/statm").split[1].to_i * 4096 rescue 0

    # addresses in the messages of NoMethodError (`#<K0:0x...>`)
    def norm_out(s) = s.gsub(/(#<[A-Za-z0-9:]+):0x\h+/, '\1')

    def norm_err(s) = s.lines.reject { |l| l.start_with?('jit:') }.join

    def cruby(dir) = exec(dir, {}, [@ruby, '-W0', '--disable-gems'], 'cruby')

    def mode(dir, name)
      env, args, = MODES.fetch(name)
      exec(dir, env, [@garuby, *args], name)
    end

    # Everything about one program: { 'cruby' => Res, 'interp' => Res, ... } and the findings
    # [[class, mode, key], ...].  Classes: :invalid (CRuby did not finish: nothing to compare),
    # :jit (b), :crash and :timeout (c), :interp (a), :noopt (interp with and without opt_*),
    # :gc (interp with and without GC stress).
    def evaluate(dir, only: nil)
      res = { 'cruby' => cruby(dir) }
      c = res['cruby']
      return [res, [[:invalid, 'cruby', c.status]]] if c.timeout? || c.status.start_with?('signal') ||
                                                        c.err =~ /NoMemoryError|SystemStackError|SyntaxError/
      found = []
      names = only || MODES.keys - ['gc']
      if names.include?('interp') && (res['interp'] = mode(dir, 'interp')).timeout?
        # the other modes would only wait as long
        return [res, [[:timeout, 'interp', res['interp'].status]]]
      end
      names.each do |name|
        base = MODES[name][2]
        res[base] ||= mode(dir, base) if base
        r = res[name] ||= mode(dir, name)
        if r.crash? then found << [:crash, name, crash_key(r)]
        elsif r.timeout?
          # GC stress alone may be what is slow
          slow = name == 'jit1-gc' && (res['gc'] ||= mode(dir, 'gc')).timeout?
          # a program that takes long without the JIT too is slow, not hung
          slow ||= res['interp'] && res['interp'].time > @timeout / 5.0
          found << [slow ? :slow : :timeout, name, r.status]
        end
        next unless base
        b = res[base]
        next if r.same?(b) || r.crash? || r.timeout? || b.crash? || b.timeout?
        cls = { 'noopt' => :noopt, 'gc' => :gc }.fetch(name, :jit)
        found << [cls, name, diff_key(b, r)]
      end
      g = res['interp']
      if g && !g.crash? && !g.timeout? && !File.read(File.join(dir, 't.rb')).include?('# jitfuzz: no-oracle')
        if g.out != c.out || g.status != c.status then found << [:interp, 'interp', diff_key(c, g)]
        elsif err_shape(g.err) != err_shape(c.err) then found << [:interp_stderr, 'interp', "#{err_shape(c.err)} <> #{err_shape(g.err)}"]
        end
      end
      [res, found]
    end

    # the uncaught exception's line, without what differs by design
    def err_shape(e) = (e.lines.first || '').sub(/\A.*?t\.rb/, 't.rb').gsub(/\e\[[0-9;]*m/, '').strip[0, 120]

    def crash_key(r)
      l = r.err.lines.find { |x| x.include?('panicked at') } || r.err.lines.last || ''
      "#{r.status} #{l.strip[0, 100]}"
    end

    def shape(l) = l.sub(/\Ad\d+ \d+ /, '').gsub(/\d+/, 'N')[0, 70]

    # the first line that differs, digits blanked: findings with one cause mostly share it
    def diff_key(a, b)
      return "status #{a.status} <> #{b.status}" if a.out == b.out && a.status != b.status
      return "stderr #{err_shape(a.err)} <> #{err_shape(b.err)}" if a.out == b.out
      x = a.out.lines
      y = b.out.lines
      i = (0...[x.size, y.size].max).find { |k| x[k] != y[k] }
      "#{shape((x[i] || '<end>').chomp)} <> #{shape((y[i] || '<end>').chomp)}"
    end
  end

  def self.report(res, found)
    s = +''
    found.each { |cls, mode, key| s << "#{cls} #{mode}: #{key}\n" }
    res.each do |name, r|
      s << "== #{name}: #{r.status}, #{r.out.lines.size} lines of stdout\n"
      s << r.err.lines.first(5).map { |l| "   stderr: #{l}" }.join unless r.err.empty?
    end
    s
  end
end
