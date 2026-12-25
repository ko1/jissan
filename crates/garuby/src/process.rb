# Child processes (docs/io.md 5): `system`, `spawn`, `exec`, backquotes, `IO.popen`, `Process.wait` and what they give.
# Loaded with io.rb (stdio.rs load_full).
module Process
  WNOHANG = 1
  WUNTRACED = 2

  class Status
    attr_reader :pid

    class << self
      undef_method :new
      def __make(pid, raw) = allocate.__send__(:__set, pid, raw)

      def wait(pid = -1, flags = 0)
        r = Process.__send__(:__wait, IO.__int(pid), IO.__int(flags))
        Array === r ? __make(*r) : r.nil? ? nil : __make(-1, 0)
      end
    end

    private def __set(pid, raw)
      @pid = pid
      @raw = raw
      freeze
    end

    def to_i = @raw
    def exited? = @raw & 0x7f == 0
    def signaled? = @raw & 0x7f != 0 && @raw & 0x7f != 0x7f
    def stopped? = @raw & 0xff == 0x7f
    def stopsig = stopped? ? @raw >> 8 & 0xff : nil
    def exitstatus = exited? ? @raw >> 8 & 0xff : nil
    def termsig = signaled? ? @raw & 0x7f : nil
    def success? = exited? ? exitstatus == 0 : nil
    def coredump? = @raw & 0x80 != 0
    def ==(o) = o.is_a?(Status) ? @raw == o.to_i : @raw == o
    def instance_variables = []

    def to_s
      s = +"pid #{@pid}"
      s << __signal(" stopped", stopsig) if stopped?
      s << __signal("", termsig) if signaled?
      s << " exit #{exitstatus}" if exited?
      s << " (core dumped)" if coredump? && signaled?
      s
    end

    private def __signal(what, n) = Signal.signame(n) ? "#{what} SIG#{Signal.signame(n)} (signal #{n})" : "#{what} signal #{n}"

    def inspect = "#<Process::Status: #{to_s}>"
  end

  # What `detach` gives.  (No Thread waits: the child is waited for when it is asked, and at the end of others.)
  class Waiter
    attr_reader :pid

    def initialize(pid) = @pid = pid

    def value
      return @value if @done
      r = Process.__send__(:__wait, @pid, 0)
      @done = true
      @value = Array === r ? Status.__make(*r) : nil
    end

    def join(limit = nil)
      if limit
        t = Process.clock_gettime(CLOCK_MONOTONIC) + limit
        while alive?
          return nil if Process.clock_gettime(CLOCK_MONOTONIC) >= t
          sleep 0.001
        end
      end
      value
      self
    end

    def alive?
      return false if @done
      r = Process.__send__(:__wait, @pid, WNOHANG)
      return true if r.nil?
      @done = true
      @value = Array === r ? Status.__make(*r) : nil
      false
    end

    def status = alive? ? "sleep" : false
    def [](k) = k == :pid ? @pid : nil
  end

  # The arguments of a command (CRuby's rb_execarg): what `__spawn` takes.
  class Spec__ # :nodoc:
    META = "*?{}[]<>()~&|\\$;'`\"\n#=%"
    RESERVED = %w[. : break case continue do done elif else esac eval exec exit export fi for if in readonly return set shift then times trap unset until while !].freeze
    attr_reader :prog, :opened, :chdir, :argv, :exception

    # `loose`: a key that is not known is no matter (`popen`).
    def initialize(args, opts, exception = false, loose = false)
      @loose = loose
      args = args.dup
      env = nil
      if !args.empty? && !(String === args[0]) && !(Array === args[0]) && IO.__has?(args[0], :to_hash)
        env = args.shift.to_hash
      end
      if args.size > 0 && Hash === args[-1]
        opts = args.pop.merge(opts)
      end
      raise ArgumentError, "wrong number of arguments (given 0, expected 1+)" if args.empty?
      @env = []
      env&.each do |k, v|
        k = IO.__str(k)
        raise ArgumentError, "string contains null byte" if k.include?("\0")
        raise ArgumentError, "environment name contains a equal : #{k}" if k.include?("=")
        v = IO.__str(v) unless nil == v
        raise ArgumentError, "string contains null byte" if v&.include?("\0")
        @env << k << v
      end
      command(args)
      @fds = []
      @opened = []
      @last = []
      @exception = false
      opts.each { |k, v| option(k, v, exception) }
      @fds.concat(@last)
    end

    def command(args)
      first = args[0]
      if !(String === first) && (Array === first || IO.__has?(first, :to_ary))
        first = first.to_ary
        raise ArgumentError, "wrong first argument" unless first.size == 2
        @prog = word(first[0])
        @argv = [word(first[1]), *args[1..].map { |x| word(x) }]
      else
        cmd = word(first)
        if args.size == 1
          words = cmd.split(/[ \t\n]+/).reject(&:empty?)
          if words.empty? && cmd.empty? || cmd.each_char.any? { |c| META.include?(c) } && !plain?(cmd) || RESERVED.include?(words[0])
            @prog = "/bin/sh"
            @argv = ["sh", "-c", cmd]
            @prog, @argv = "", [""] if cmd.empty?
          else
            @prog = words[0] || ""
            @argv = words.empty? ? [""] : words
          end
        else
          @prog = cmd
          @argv = args.map { |x| word(x) }
        end
      end
    end

    # `=` and `%` need the shell in the first word only; `#` only where a word starts.
    def plain?(cmd)
      first, rest = cmd.lstrip.split(/[ \t\n]/, 2)
      return false if first.nil? || cmd.match?(/[*?{}\[\]<>()~&|\\$;'`"\n]/) || first.match?(/[=%]/)
      !cmd.match?(/(\A|[ \t])#/)
    end

    def word(x)
      s = IO.__str(x)
      raise ArgumentError, "string contains null byte" if s.include?("\0")
      s
    end

    def option(k, v, exception)
      case k
      when :unsetenv_others then @clear = v ? true : false
      when :chdir then @chdir = IO.__path(v)
      when :umask then @umask = IO.__int(v)
      when :close_others then @close_others = v ? true : false
      when :pgroup
        @pgroup = case v
                  when nil, false then nil
                  when true then 0
                  else
                    n = IO.__int(v)
                    raise ArgumentError, "negative process group ID : #{n}" if n < 0
                    n
                  end
      when :exception
        raise ArgumentError, "exception option is not allowed" unless exception
        @exception = v
      when :in, :out, :err, Integer, IO then redirect([number(k)], v)
      when Array then redirect(k.map { |x| number(x) }, v)
      when Symbol
        raise NotImplementedError, "the option #{k}: of a child is not implemented" if k.start_with?("rlimit_")
        raise ArgumentError, "wrong exec option symbol: #{k}" unless @loose
      else
        raise ArgumentError, "wrong exec option: #{k.class}"
      end
    end

    def number(x)
      case x
      when :in then 0
      when :out then 1
      when :err then 2
      when Integer
        raise ArgumentError, "negative file descriptor" if x < 0
        x
      when Symbol then raise ArgumentError, "wrong exec redirect symbol: #{x}"
      else
        raise ArgumentError, "wrong exec redirect action" unless IO.__has?(x, :to_io)
        io = IO.__io(x)
        io.__send__(:__io_blocking, io)
        n = IO.instance_method(:fileno).bind_call(io)
        n
      end
    end

    def redirect(keys, v)
      case v
      when :close, nil
        raise ArgumentError, "wrong exec redirect action" if nil == v
        keys.each { |k| @fds << k << nil }
      when Array
        if v[0] == :child && v.size == 2
          n = number(v[1])
          keys.each { |k| @last << k << (-1 - n) }
        else
          flags = v[1].nil? ? 0 : IO.__mode(v[1], nil, nil).flags
          open(keys, v[0], flags, v[2].nil? ? 0o644 : IO.__int(v[2]))
        end
      when Symbol, Integer, IO
        n = number(v)
        keys.each { |k| @fds << k << n }
      else
        if !(String === v) && !IO.__has?(v, :to_path) && IO.__has?(v, :to_io)
          n = number(v)
          keys.each { |k| @fds << k << n }
        else
          raise ArgumentError, "wrong exec redirect action" unless String === v || IO.__has?(v, :to_path) || IO.__has?(v, :to_str)
          open(keys, v, keys.all? { |k| k == 1 || k == 2 } ? 0o1101 : 0, 0o644)
        end
      end
    end

    # (opened when it runs: an option after it may be wrong)
    def open(keys, path, flags, perm)
      file = [IO.__path(path), flags, perm]
      keys.each { |k| @fds << k << file }
    end

    def open_files(fds)
      made = {}.compare_by_identity
      fds.map do |x|
        next x unless Array === x
        made[x] ||= begin
          fd = Kernel.__send__(:__fd_open, *x)
          @opened << fd
          fd
        rescue SystemCallError => e
          raise e.class, x[0]
        end
      end
    end

    # (CRuby's check_exec_fds) No number twice; one that is the child's own is of a redirection.
    def check_fds(fds)
      to = {}
      fds.each_slice(2) { |n, x| to.key?(n) ? raise(ArgumentError, "fd #{n} specified twice") : to[n] = x }
      own = ->(x) { Integer === x && x < 0 }
      return fds unless to.any? { |_, x| own.(x) }
      fds.each_slice(2).flat_map do |n, x|
        next [n, x] unless own.(x)
        old = last = -1 - x
        depth = 0
        while own.(to[last])
          last = -1 - to[last]
          raise ArgumentError, "cyclic child fd redirection from #{old}" if (depth += 1) > to.size
        end
        raise ArgumentError, "child fd #{old} is not redirected" if to[last].nil?
        [n, -1 - last]
      end
    end
    private :open_files, :check_fds, :command, :plain?, :word, :option, :number, :redirect, :open

    # `more`: the ends of pipes, before the program's own redirections.
    def run(how, more = [])
      fds = more + @fds
      fds = open_files(check_fds(fds))
      if @close_others
        targets = fds.each_slice(2).map(&:first)
        Kernel.__send__(:__fds).each { |n| fds << n << nil unless targets.include?(n) }
      end
      raise Errno::ENOENT, @prog if @prog.empty?
      Kernel.__send__(how, @prog, @argv, @env, @clear, fds, @chdir, @pgroup, @umask)
    ensure
      @opened.each { |fd| Kernel.__send__(:__fd_close, fd) }
    end

    def shown = @prog == "/bin/sh" && @argv[1] == "-c" ? @argv[2] : @prog

    # The exception of a `run` that failed.
    def error(errno)
      return Errno::EBADF.new("dup2") if errno == 9
      what = @chdir && !File.directory?(@chdir) ? @chdir : @prog == "/bin/sh" ? "/bin/sh" : @prog
      Errno.__class_of(errno).new(what)
    end

    def start(more = [])
      pid = run(:__spawn, more)
      raise error(-pid) if pid < 0
      pid
    end
  end
  private_constant :Spec__

  def self.__spec(args, opts, exception = false, loose = false) = Spec__.new(args, opts, exception, loose)

  class << self
    def spawn(*args, **opts) = __spec(args, opts).start

    def exec(*args, **opts)
      s = __spec(args, opts)
      raise s.error(s.run(:__exec))
    end

    def wait(pid = -1, flags = 0)
      r = __wait(IO.__int(pid), flags.nil? ? 0 : IO.__int(flags))
      if Integer === r
        __set_status(nil)
        raise Errno.__class_of(r)
      end
      __set_status(r)
      r && r[0]
    end
    alias waitpid wait

    def wait2(pid = -1, flags = 0)
      n = wait(pid, flags)
      n && [n, $?]
    end
    alias waitpid2 wait2

    def waitall
      r = []
      loop { r << wait2 }
    rescue Errno::ECHILD
      r
    end

    # [real uid, gid, effective uid, gid, groups]
    def __ids = (File.__loaded; __file_ids)
    private :__ids
    def uid = __ids[0]
    def gid = __ids[1]
    def euid = __ids[2]
    def egid = __ids[3]
    def groups = __ids[4]
    def ppid = File.binread("/proc/self/status")[/^PPid:\s*(\d+)/, 1].to_i

    # The fields of /proc/PID/stat after the name.
    def __stat_of(pid)
      pid = IO.__int(pid)
      File.binread("/proc/#{pid == 0 ? "self" : pid}/stat").split(")").last.split
    rescue Errno::ENOENT
      raise Errno::ESRCH
    end
    private :__stat_of
    def getpgid(pid) = __stat_of(pid)[2].to_i
    def getpgrp = getpgid(0)
    def getsid(pid = 0) = __stat_of(pid)[3].to_i

    def detach(pid) = Waiter.new(IO.__int(pid))
    def last_status = $?
  end
end

class IO
  def self.popen(*args, **opts)
    env = !args.empty? && !(String === args[0]) && !(Array === args[0]) && IO.__has?(args[0], :to_hash) ? args.shift : nil
    raise ArgumentError, "wrong number of arguments (given #{args.size}, expected 1..2)" unless (1..2).cover?(args.size)
    cmd, mode = args
    own = opts.slice(*Mode__::OPTS)
    rest = opts.reject { |k, _| Mode__::OPTS.include?(k) }
    cmd = Array === cmd || !(String === cmd) && IO.__has?(cmd, :to_ary) ? cmd.to_ary.dup : IO.__str(cmd)
    raise NotImplementedError, "fork() function is unimplemented on this machine" if cmd == "-"
    if Array === cmd
      env = cmd.shift if Hash === cmd[0]
      raise ArgumentError, "wrong number of arguments (given 0, expected 1+)" if cmd.empty? || cmd.size == 1 && Hash === cmd[0]
      cmd[0] = [cmd[0], cmd[0]] if cmd.count { |x| !(Hash === x) } == 1 && !(Array === cmd[0])
    else
      cmd = [cmd]
    end
    cmd.unshift(env) if env
    m = __mode(mode, nil, own)
    io = __popen(Process.__spec(cmd, rest, false, true), m.flags & 3)
    m.__finish(io)
    return io unless block_given?
    begin
      yield io
    ensure
      io.__send__(:__close_quietly)
    end
  end

  # `acc`: 0 reads what the child writes, 1 writes what it reads, 2 both.
  def self.__popen(spec, acc)
    r, cw = __fd_pipe if acc != 1
    cr, w = __fd_pipe if acc != 0
    more = []
    more << 0 << cr if cr
    more << 1 << cw if cw
    begin
      pid = spec.start(more)
    rescue Exception
      [r, w].each { |n| __fd_close(n) if n }
      raise
    ensure
      [cr, cw].each { |n| __fd_close(n) if n }
    end
    io = allocate
    __io_pipe_end(io, r || w, r.nil?)
    __io_child(io, r && w, pid)
    io
  end
  private_class_method :__popen
end

module Kernel
  # `$?`, of [pid, raw status], nil, or (true) a child that is gone.
  private def __set_status(r) = __set_status_obj(Array === r ? Process::Status.__make(*r) : nil)

  # Runs the command and waits: true if it exited 0, false if not, nil if it could not start.
  private def system(*args, exception: false, **opts)
    s = Process.__spec(args, opts, true)
    ex = exception || s.exception
    r = s.run(:__spawn_wait)
    if Integer === r
      __set_status([$$, 127 << 8])
      raise s.error(-r) if ex
      return nil
    end
    __set_status(r)
    st = $?
    if ex && !st.success?
      raise RuntimeError, "Command failed with#{st.to_s.sub(/\Apid \d+/, "")}: #{s.shown}"
    end
    st.success? ? true : false
  end

  private def `(cmd)
    cmd = IO.__str(cmd)
    s = Process.__spec([cmd], {})
    io = IO.__send__(:__popen, s, 0)
    out = io.read
    io.close
    out
  end

  private def spawn(*args, **opts) = Process.spawn(*args, **opts)
  private def exec(*args, **opts) = Process.exec(*args, **opts)
end

