# Core methods of later additions, loaded the first time a call finds one of them missing (vm.rs `missing_ext`: it
# scans this file for `def <name>`).  Not in prelude.rb: startup does not pay for them.  The natives are `__bindex`,
# `__brindex` and `__ord` (builtins.rs `ext_natives`).

class UncaughtThrowError < ArgumentError
  attr_reader :tag, :value

  def initialize(tag, value, *rest)
    @tag = tag
    @value = value
    super(*rest)
  end
end

class SystemExit < Exception
  attr_reader :status

  def initialize(*args)
    st = 0
    if args[0] == true
      args.shift
    elsif args[0] == false
      st = 1
      args.shift
    elsif args[0].is_a?(Integer)
      st = args.shift
    end
    @status = st
    super(*args)
  end

  def success? = @status == 0
end

module Process
  # process.rb has the real ones (it is never read before this file).
  def self.spawn(...) = (__load_io; spawn(...))
  def self.exec(...) = (__load_io; exec(...))
  def self.wait(...) = (__load_io; wait(...))
  def self.wait2(...) = (__load_io; wait2(...))
  def self.waitpid(...) = (__load_io; waitpid(...))
  def self.waitpid2(...) = (__load_io; waitpid2(...))
  def self.waitall(...) = (__load_io; waitall(...))
  def self.detach(...) = (__load_io; detach(...))
  def self.last_status(...) = (__load_io; last_status(...))
  def self.uid(...) = (__load_io; uid(...))
  def self.gid(...) = (__load_io; gid(...))
  def self.euid(...) = (__load_io; euid(...))
  def self.egid(...) = (__load_io; egid(...))
  def self.groups(...) = (__load_io; groups(...))
  def self.ppid(...) = (__load_io; ppid(...))
  def self.getpgid(...) = (__load_io; getpgid(...))
  def self.getpgrp(...) = (__load_io; getpgrp(...))
  def self.getsid(...) = (__load_io; getsid(...))

  # Public module functions (Kernel's own are private).
  def self.exit(*args) = Kernel.exit(*args)
  def self.exit!(*args) = Kernel.exit!(*args)
  def self.abort(*args) = Kernel.abort(*args)

  # (signals.rs has the real one: `__define_signals`)
  def kill(*) = nil
  #: private :kill
  #: def self.kill(*)
end

module Signal
  LIST = {"EXIT" => 0, "HUP" => 1, "INT" => 2, "QUIT" => 3, "ILL" => 4, "TRAP" => 5, "ABRT" => 6, "IOT" => 6, "FPE" => 8, "KILL" => 9, "BUS" => 7, "SEGV" => 11, "SYS" => 31, "PIPE" => 13, "ALRM" => 14, "TERM" => 15, "URG" => 23, "STOP" => 19, "TSTP" => 20, "CONT" => 18, "CHLD" => 17, "CLD" => 17, "TTIN" => 21, "TTOU" => 22, "IO" => 29, "XCPU" => 24, "XFSZ" => 25, "VTALRM" => 26, "PROF" => 27, "WINCH" => 28, "USR1" => 10, "USR2" => 12, "PWR" => 30, "POLL" => 29}.freeze

  private_constant :LIST # (the first one defines `public_constant`)

  def self.list = LIST.dup
end

#: class Module
  #: def public_constant(*)
#: end

class SignalException < Exception
  attr_reader :signo

  def initialize(*args)
    @signo, message = __signal_exception(*args)
    super(message)
  end

  def signm = message
end

class Interrupt < SignalException
  def initialize(msg = nil) = super(2, msg)
end

class Exception
  def self.exception(*args) = new(*args)

  def exception(*args)
    return self if args.empty? || (args.size == 1 && args[0].equal?(self))
    raise ArgumentError, "wrong number of arguments (given #{args.size}, expected 0..1)" if args.size > 1
    e = clone
    Exception.instance_method(:initialize).bind_call(e, args[0])
    e
  end

  def detailed_message(highlight: false, **)
    msg = message.to_s
    cls = self.class.name || self.class.to_s
    return "unhandled exception" if msg.empty?
    first, rest = msg.split("\n", 2)
    first ||= ""
    if highlight
      out = +"\e[1m#{first} (\e[1;4m#{cls}\e[m\e[1m)\e[m"
      rest&.each_line("\n", chomp: true) { |l| out << "\n\e[1m#{l}\e[m" }
      out
    else
      rest ? "#{first} (#{cls})\n#{rest}" : "#{first} (#{cls})"
    end
  end

  def full_message(highlight: false, order: :top, **)
    bt = backtrace
    head = bt ? bt[0] : "#{caller(1, 1)&.first.to_s.sub(/:in .*/, '')}:in 'full_message'"
    dm = detailed_message(highlight: highlight)
    lines = bt ? bt[1..] : []
    out = +""
    if order == :bottom
      out << "Traceback (most recent call last):\n"
      lines.each_with_index.reverse_each { |l, i| out << "\t#{i + 1}: from #{l}\n" }
      out << "#{head}: #{dm}\n"
    else
      out << "#{head}: #{dm}\n"
      lines.each { |l| out << "\tfrom #{l}\n" }
    end
    c = cause
    out << c.full_message(highlight: highlight, order: order) if c && c != self && order != :bottom
    out
  end
end

module Kernel
  # main.include (the top level's), as a private Kernel method: any other receiver is a NoMethodError.
  def include(*mods)
    return super unless to_s == "main"
    Object.include(*mods)
  end
  private :include

  # Own singleton class plus the modules extended / prepended to it (before the superclass's singleton class).
  def singleton_method(name)
    name = name.to_sym
    begin
      sc = singleton_class
    rescue TypeError
      raise NameError.new("undefined singleton method '#{name}' for '#{inspect}'", name, receiver: self)
    end
    inherited = sc.superclass.ancestors
    sc.ancestors.each do |m|
      next if inherited.include?(m)
      return method(name) if m.instance_methods(false).include?(name) || m.private_instance_methods(false).include?(name)
    end
    raise NameError.new("undefined singleton method '#{name}' for '#{inspect}'", name, receiver: self)
  end

  def exit(status = true)
    raise SystemExit.new(status, "exit")
  end

  def exit!(status = false)
    status = status == true ? 0 : status == false ? 1 : status
    __exit_now(status)
  end

  def abort(msg = nil)
    if msg
      $stderr.puts msg
      raise SystemExit.new(1, msg)
    end
    $stderr.print $!.full_message(highlight: false) if $!
    raise SystemExit.new(1, "exit")
  end

  def sleep(secs = nil)
    return __sleep(nil) if secs.nil?
    raise TypeError, "can't convert #{secs.class} into time interval" unless secs.is_a?(Numeric)
    raise ArgumentError, "time interval must not be negative" if secs < 0
    __sleep(secs.to_f)
  end

  def trap(*) = nil

  private def __trap_eval(src) = eval(src, TOPLEVEL_BINDING)

  def printf(*args)
    return nil if args.empty?
    print format(*args)
    nil
  end

  def putc(c)
    print(c.is_a?(Integer) ? (c & 0xff).chr : c.to_str[0])
    c
  end

  def Hash(v)
    return {} if v.nil? || v == []
    return v if v.is_a?(Hash)
    return v.to_hash if v.respond_to?(:to_hash)
    raise TypeError, "can't convert #{v.class} into Hash"
  end

  # Private Kernel methods that are also Kernel's own (CRuby: module_function).
  module_function :exit, :exit!, :abort, :sleep, :catch, :throw, :printf, :putc, :Hash

  __define_signals
  #: module_function :trap

  def itself = self

  def display(out = $stdout)
    out.write(self)
    nil
  end
end

class NilClass
  def to_h = {}
end

class String
  # What CRuby's StringValue / NUM2LONG do to an argument: to_str / to_int (TypeError when it has none).
  # (written for a BasicObject too: no method of the argument is called but the conversion)
  def __tname(o)
    return "nil" if NilClass === o
    return "true" if TrueClass === o
    return "false" if FalseClass === o
    ::Kernel.instance_method(:class).bind_call(o)
  end

  def __sconv(o)
    String.try_convert(o) or raise TypeError, "no implicit conversion of #{__tname(o)} into String"
  end

  def __iconv(o)
    return o if Integer === o
    raise TypeError, "no implicit conversion from nil to integer" if NilClass === o
    raise TypeError, "no implicit conversion of #{__tname(o)} into Integer" unless ::Kernel.instance_method(:respond_to?).bind_call(o, :to_int)
    r = o.to_int
    raise TypeError, "can't convert #{__tname(o)} to Integer (#{__tname(o)}#to_int gives #{__tname(r)})" unless Integer === r
    r
  end
  # The pattern of `partition`: a String, or what has `to_str`.
  def __pconv(o)
    String.try_convert(o) or raise TypeError, "type mismatch: #{__tname(o)} given"
  end
  private :__tname, :__sconv, :__iconv, :__pconv

  def upto(max, excl = false)
    return to_enum(:upto, max, excl) unless block_given?
    max = __sconv(max)
    __bindex(max, 0) # (a CompatibilityError if the two do not go together)
    ascii = ascii_only? && max.ascii_only?
    if size == 1 && max.size == 1 && ascii
      c, e = ord, max.ord
      return self if c > e || (excl && c == e)
      loop do
        yield __byte(c)
        break if !excl && c == e
        c += 1
        break if excl && c == e
      end
      return self
    end
    if ascii && /\A\d+\z/.match?(self) && /\A\d+\z/.match?(max)
      width = size
      b, e = to_i, max.to_i
      e -= 1 if excl
      b.upto(e) { |i| yield i.to_s.rjust(width, "0") }
      return self
    end
    n = self <=> max
    return self if n > 0 || (excl && n == 0)
    after = max.succ
    cur = dup
    until cur == after
      nxt = (excl || cur != max) ? cur.succ : nil
      yield cur
      break if nxt.nil?
      cur = nxt
      break if excl && cur == max
      break if cur.bytesize > max.bytesize || cur.empty?
    end
    self
  end

  def setbyte(i, b)
    __check_frozen
    i = __iconv(i)
    c = Integer === b ? b : __iconv(b)
    __check_frozen
    n = bytesize
    raise IndexError, "index #{i} out of string" if i >= n || i < -n
    __setbyte(i < 0 ? i + n : i, c & 0xff)
    b
  end

  def index(pat, pos = 0)
    pos = __iconv(pos)
    pos += size if pos < 0
    if pat.is_a?(Regexp)
      # (outside: nil, `$~` too)
      m = pos < 0 || pos > size ? pat.__send__(:__match, nil) : pat.__send__(:__match, self, pos)
      return m ? m.begin(0) : nil
    end
    return nil if pos < 0 || pos > size
    pat = __sconv(pat)
    bi = __bindex(pat, pos == 0 ? 0 : self[0, pos].bytesize)
    bi && byteslice(0, bi).size
  end

  def rindex(pat, pos = size)
    pos = __iconv(pos)
    pos += size if pos < 0
    return (pat.__send__(:__match, nil) if pat.is_a?(Regexp)) if pos < 0
    pos = size if pos > size
    if pat.is_a?(Regexp)
      m = pat.__send__(:__rmatch, self, pos)
      return m && m.begin(0)
    end
    pat = __sconv(pat)
    bi = __brindex(pat, self[0, pos].bytesize)
    bi && byteslice(0, bi).size
  end

  def __range_end(i)
    i = __iconv(i)
    raise RangeError, "bignum too big to convert into 'long'" if i.bit_length > 63
    i
  end
  private :__range_end

  def []=(*args)
    __check_frozen
    val = args.pop
    a = args[0]
    a = __iconv(a) unless Integer === a || Range === a || String === a || Regexp === a
    case a
    when Integer
      len = args[1]
      len = __iconv(len) if len
      i = a < 0 ? a + size : a
      raise IndexError, "negative length #{len}" if len && len < 0
      val = __sconv(val)
      if i < 0 || i > size
        self + val # (a CompatibilityError comes first)
        raise IndexError, "index #{a} out of string"
      end
      __splice(i, len || 1, val)
    when Range
      s = __range_end(a.begin || 0)
      s += size if s < 0
      raise RangeError, "#{a} out of range" if s < 0 || s > size
      e = __range_end(a.end || size)
      e += size if e < 0
      e += 1 if !a.exclude_end? && a.end
      __splice(s, [e - s, 0].max, val)
    when String
      i = index(a)
      raise IndexError, "string not matched" unless i
      __splice(i, a.size, val)
    when Regexp
      m = a.__send__(:__match, self)
      raise IndexError, "regexp not matched" unless m
      cap = args[1] || 0
      if Integer === cap
        raise IndexError, "index #{cap} out of regexp" if cap >= m.size || cap < 0 && cap <= -m.size
        cap += m.size if cap < 0
      end
      b = m.begin(cap)
      raise IndexError, "regexp group #{Integer === cap ? cap : m.regexp.named_captures[cap.to_s][-1]} not matched" unless b
      __splice(b, m[cap].size, val)
    else
      raise TypeError, "no implicit conversion of #{a.class} into Integer"
    end
    val
  end

  def slice!(*args)
    __check_frozen
    r = self[*args]
    return nil unless r
    self[*args] = ""
    r
  end

  def insert(i, s)
    __check_frozen
    i = __iconv(i)
    return self << s if i == -1
    i += size + 1 if i < 0
    self[i, 0] = s
    self
  end

  def prepend(*ss)
    __check_frozen
    return self if ss.empty?
    __splice(0, 0, ss.size == 1 ? ss[0] : ss.map { |x| __sconv(x) }.join)
  end

  def partition(pat)
    if pat.is_a?(Regexp)
      m = pat.__send__(:__match, self)
      return m ? [m.pre_match, m[0], m.post_match] : [String.new(self), byteslice(0, 0), byteslice(0, 0)]
    end
    pat = __pconv(pat)
    i = __bindex(pat, 0)
    i ? [byteslice(0, i), pat, byteslice(i + pat.bytesize..)] : [String.new(self), byteslice(0, 0), byteslice(0, 0)]
  end

  def rpartition(pat)
    if pat.is_a?(Regexp)
      m = pat.__send__(:__rmatch, self, size)
      return m ? [m.pre_match, m[0], m.post_match] : [byteslice(0, 0), byteslice(0, 0), String.new(self)]
    end
    pat = __pconv(pat)
    i = rindex(pat)
    return [byteslice(0, 0), byteslice(0, 0), String.new(self)] unless i
    [self[0, i], pat, self[i + pat.size..]]
  end

  def delete_prefix(p)
    byteslice(__prefix(p)..)
  end

  def delete_suffix(s)
    byteslice(0, bytesize - __suffix(s))
  end

  def delete_prefix!(p)
    __check_frozen
    n = __prefix(p)
    n == 0 ? nil : replace(byteslice(n..))
  end

  def delete_suffix!(s)
    __check_frozen
    n = __suffix(s)
    n == 0 ? nil : replace(byteslice(0, bytesize - n))
  end

  def casecmp(o)
    o = String.try_convert(o) or return nil
    __casecmp(o)
  end

  def casecmp?(o)
    o = String.try_convert(o) or return nil
    return nil if __casecmp(o).nil?
    downcase == o.downcase
  end

  def chr = byteslice(0, 0) + (self[0] || "")

  def oct
    s = __number.b.sub(/\A\s+/, "").delete("_")
    neg = s.start_with?("-")
    s = s.sub(/\A[-+]/, "")
    base = 8
    if (m = /\A0([xXbBdDoO])/.match(s))
      base = { "x" => 16, "b" => 2, "d" => 10, "o" => 8 }[m[1].downcase]
      s = s[2..]
    end
    n = s.to_i(base)
    neg ? -n : n
  end

  def reverse! = (__check_frozen; replace(reverse))

  def each_grapheme_cluster(&b)
    return to_enum(:each_grapheme_cluster) { grapheme_clusters.size } unless b
    grapheme_clusters(&b)
  end

  # As CRuby: lib/unicode_normalize, read at the first call.  (There is no Ractor, in
  # which it keeps its tables.)
  def __normalizer
    return if defined?(::UnicodeNormalize.normalize)
    unless defined?(::Ractor)
      r = Module.new do
        @kept = {}
        def self.store_if_absent(k) = @kept.fetch(k) { @kept[k] = yield }
      end
      Object.const_set(:UnicodeNormalize, Module.new).const_set(:Ractor, r)
      ::UnicodeNormalize.private_constant(:Ractor)
    end
    require "unicode_normalize/normalize"
  end
  private :__normalizer

  def unicode_normalize(form = :nfc)
    __normalizer
    UnicodeNormalize.normalize(self, form)
  end

  def unicode_normalize!(form = :nfc) = replace(unicode_normalize(form))

  def unicode_normalized?(form = :nfc)
    __normalizer
    UnicodeNormalize.normalized?(self, form)
  end

  def __byte_pos(pos)
    raise IndexError, "offset #{pos} does not land on character boundary" unless __at_char?(pos)
    pos
  end

  # The bytes `r` names, for `bytesplice`.
  def __byte_range(r)
    raise TypeError, "wrong argument type #{__tname(r)} (expected Range)" unless r.is_a?(Range)
    b = r.begin ? __iconv(r.begin) : 0
    e = r.end ? __iconv(r.end) : -1
    t = bytesize
    b += t if b < 0
    raise RangeError, "#{r} out of range" if b < 0 || b > t
    e += t if e < 0
    e += 1 unless r.exclude_end? && r.end
    e = t if e > t
    [b, e > b ? e - b : 0]
  end

  # `len` bytes from `i`, inside the String and between characters (`str_check_beg_len`).
  def __byte_span(i, len)
    raise IndexError, "negative length #{len}" if len < 0
    t = bytesize
    raise IndexError, "index #{i} out of string" if i > t || i < -t
    i += t if i < 0
    len = t - i if len > t - i
    [__byte_pos(i), __byte_pos(i + len) - i]
  end
  private :__byte_pos, :__byte_range, :__byte_span

  def byteindex(pat, pos = 0)
    pos = __iconv(pos)
    pos += bytesize if pos < 0
    return (pat.__send__(:__match, nil) if pat.is_a?(Regexp)) if pos < 0 || pos > bytesize
    __byte_pos(pos)
    return __bindex(__sconv(pat), pos) unless pat.is_a?(Regexp)
    m = pat.__send__(:__match, self, byteslice(0, pos).size)
    m && m.bytebegin(0)
  end

  def byterindex(pat, pos = bytesize)
    pos = __iconv(pos)
    pos += bytesize if pos < 0
    return (pat.__send__(:__match, nil) if pat.is_a?(Regexp)) if pos < 0
    __byte_pos(pos = pos > bytesize ? bytesize : pos)
    return __brindex(__sconv(pat), pos) unless pat.is_a?(Regexp)
    m = pat.__send__(:__rmatch, self, byteslice(0, pos).size)
    m && m.bytebegin(0)
  end

  def bytesplice(*a)
    __check_frozen
    n = a.size
    raise ArgumentError, "wrong number of arguments (given #{n}, expected 2..5)" if n < 2 || n > 5
    raise ArgumentError, "wrong number of arguments (given #{n}, expected 2, 3, or 5)" if n == 4
    if n == 2 || n == 3 && !a[0].is_a?(Integer)
      i, len = __byte_range(a[0])
      val = __sconv(a[1])
      from = val.__send__(:__byte_range, a[2]) if n == 3
    else
      i, len = __iconv(a[0]), __iconv(a[1])
      val = __sconv(a[2])
      from = [__iconv(a[3]), __iconv(a[4])] if n == 5
    end
    # (after every conversion: one may have changed either String)
    i, len = __byte_span(i, len)
    __bsplice(i, len, val, *(from ? val.__send__(:__byte_span, *from) : [0, val.bytesize]))
  end

  def append_as_bytes(*objs)
    __check_frozen
    objs.each { |o| raise TypeError, "wrong argument type #{o.class} (expected String or Integer)" unless Integer === o || String === o }
    objs.each { |o| __bput(bytesize, Integer === o ? __byte(o & 0xff) : o) }
    self
  end

  def undump
    raise RuntimeError, "non-ASCII character detected" unless ascii_only?
    raise RuntimeError, "string contains null byte" if include?("\0")
    raise RuntimeError, 'invalid dumped string; not wrapped with \'"\' nor \'"...".force_encoding("...")\' form' unless bytesize >= 2 && start_with?('"')
    out = byteslice(0, 0)
    utf8 = binary = false
    i = 1
    n = bytesize
    loop do
      raise RuntimeError, "unterminated dumped string" if i >= n
      c = byteslice(i)
      i += 1
      if c == '"'
        break if i == n
        rest = byteslice(i..)
        raise RuntimeError, "hex escape and Unicode escape are mixed" if utf8 && rest.include?("force_encoding")
        m = /\A(?:\.dup)?\.force_encoding\("([^"]+)"\)\z/.match(rest) or raise RuntimeError, rest.start_with?(".force_encoding", ".dup.force_encoding") ? "unterminated dumped string" : 'invalid dumped string; not wrapped with \'"\' nor \'"...".force_encoding("...")\' form'
        out.force_encoding(m[1])
        break
      end
      next out << c unless c == "\\"
      raise RuntimeError, "invalid escape" if i >= n
      c = byteslice(i)
      i += 1
      case c
      when "\\", '"', "#" then out << c
      when "n", "r", "t", "f", "v", "b", "a", "e"
        out << { "n" => "\n", "r" => "\r", "t" => "\t", "f" => "\f", "v" => "\v", "b" => "\b", "a" => "\a", "e" => "\e" }[c]
      when "u"
        raise RuntimeError, "hex escape and Unicode escape are mixed" if binary
        utf8 = true
        out.force_encoding("UTF-8")
        if byteslice(i) == "{"
          j = __bindex("}", i) or raise RuntimeError, "unterminated Unicode escape"
          list = byteslice(i + 1, j - i - 1).split
          i = j + 1
        else
          list = [byteslice(i, 4)]
          raise RuntimeError, "invalid Unicode escape" unless list[0].size == 4
          i += 4
        end
        list.each do |h|
          raise RuntimeError, "invalid Unicode escape" unless h.match?(/\A[0-9a-fA-F]{1,6}\z/)
          k = h.to_i(16)
          raise RuntimeError, "invalid Unicode codepoint (too large)" if k > 0x10ffff
          raise RuntimeError, "invalid Unicode codepoint" if (0xd800..0xdfff).cover?(k)
          out << k
        end
      when "x"
        h = byteslice(i, 2)
        raise RuntimeError, "invalid hex escape" unless h && h.match?(/\A[0-9a-fA-F]{2}\z/)
        k = h.to_i(16)
        if k > 127
          raise RuntimeError, "hex escape and Unicode escape are mixed" if utf8
          binary = true
        end
        out.append_as_bytes(k)
        i += 2
      else out << "\\" << c
      end
    end
    out
  end

  def ord
    raise ArgumentError, "empty string" if empty?
    __ord
  end

  def codepoints(&b)
    r = __codepoints
    return r unless b
    r.each(&b)
    self
  end

  def each_codepoint(&b)
    return codepoints.each unless b
    codepoints.each(&b)
    self
  end

  def each_byte(&b)
    return bytes.each unless b
    bytes.each(&b)
    self
  end

  def hex
    s = __number.b.sub(/\A\s+/, "")
    neg = s.start_with?("-")
    s = s.sub(/\A[-+]/, "")
    s = s.sub(/\A0[xX]/, "")
    n = s.to_i(16)
    neg ? -n : n
  end
end

class Symbol
  # (`__s` is the builtin to_s: the program may have one of its own)
  def id2name = __s
  def empty? = __s.empty?
  def slice(*args) = __s[*args]
  def length = __s.length
  def succ = __s.succ.to_sym
  alias next succ
  def start_with?(*a) = __s.start_with?(*a)
  def end_with?(*a) = __s.end_with?(*a)
  def upcase = __s.upcase.to_sym
  def downcase = __s.downcase.to_sym
  def capitalize = __s.capitalize.to_sym
  def swapcase = __s.swapcase.to_sym
  def casecmp(o) = Symbol === o ? __s.casecmp(o.__send__(:__s)) : nil
  def casecmp?(o) = Symbol === o ? __s.casecmp?(o.__send__(:__s)) : nil
  def [](*a) = __s[*a]
end

class Integer
  def coerce(o)
    return [o, self] if o.is_a?(Integer)
    [Float(o), to_f]
  end

  def ord = self
  def finite? = true
  def infinite? = nil
  # A Fixnum is 8 bytes; a Bignum the bytes of its magnitude (CRuby's rb_absint_numwords).
  def size = (self >> 62) == 0 || (self >> 62) == -1 ? 8 : (abs.bit_length + 7) / 8
  def numerator = self
  def denominator = 1

  def digits(base = 10)
    raise Math::DomainError, "out of domain" if self < 0
    # (rb_to_int: 2r and 1.5 become 2 and 1; a Rational base never reached 0)
    unless base.is_a?(Integer)
      raise TypeError, "no implicit conversion of #{base.nil? ? 'nil' : base.class} into Integer" unless base.respond_to?(:to_int)
      base = base.to_int
    end
    raise ArgumentError, "negative radix" if base < 0
    raise ArgumentError, "invalid radix #{base}" if base < 2
    return [0] if self == 0
    n = self
    r = []
    while n > 0
      r << n % base
      n /= base
    end
    r
  end

  def pow(e, mod = (none = true; nil)) = none ? self**e : __powmod(e, mod)

  def ceildiv(o) = -div(0 - o)

  # rb_num_coerce_bin for the ops that have no Rust fast path: o.coerce(self) once, then x.op(y).
  def __coerce_bin(o, op)
    unless o.respond_to?(:coerce)
      shown = o.nil? || o == true || o == false ? o.inspect : o.class
      raise TypeError, "#{shown} can't be coerced into Integer"
    end
    pair = o.coerce(self)
    raise TypeError, "coerce must return [x, y]" unless pair.is_a?(Array) && pair.size == 2
    pair[0].__send__(op, pair[1])
  end
  private :__coerce_bin

  def div(o)
    return self / o if o.is_a?(Integer)
    return divmod(o)[0] if o.is_a?(Float)
    __coerce_bin(o, :div)
  end

  alias modulo %

  def divmod(o)
    unless o.is_a?(Integer) || o.is_a?(Float)
      return __coerce_bin(o, :divmod)
    end
    return to_f.divmod(o) if o.is_a?(Float)
    [self / o, self % o]
  end

  def remainder(o)
    return __coerce_bin(o, :remainder) unless o.is_a?(Integer) || o.is_a?(Float)
    r = self % o
    r != 0 && (self < 0) != (o < 0) ? r - o : r
  end

  def allbits?(m) = (self & m) == m
  def anybits?(m) = (self & m) != 0
  def nobits?(m) = (self & m) == 0

  def floor(nd = 0)
    return self if nd >= 0
    p = 10**-nd
    self / p * p
  end

  def ceil(nd = 0)
    return self if nd >= 0
    p = 10**-nd
    -(-self / p * p)
  end

  def truncate(nd = 0)
    return self if nd >= 0
    self < 0 ? -(-self).floor(nd) : floor(nd)
  end

end

class Float
  def next_float = __next_float(1)
  def prev_float = __next_float(-1)
  def coerce(o) = [Float(o), self]
  def quo(o) = self / o
  def fdiv(o) = self / o
  alias modulo %

  def div(o)
    raise ZeroDivisionError, "divided by 0" if 0 == o
    (self / o).floor
  end

  def remainder(o)
    return __coerce_bin(o, :remainder) unless o.is_a?(Integer) || o.is_a?(Float)
    r = self % o
    r != 0 && (self < 0) != (o < 0) ? r - o : r
  end

  def __coerce_bin(o, op)
    unless o.respond_to?(:coerce)
      shown = o.nil? || o == true || o == false ? o.inspect : o.class
      raise TypeError, "#{shown} can't be coerced into Float"
    end
    pair = o.coerce(self)
    raise TypeError, "coerce must return [x, y]" unless pair.is_a?(Array) && pair.size == 2
    pair[0].__send__(op, pair[1])
  end
  private :__coerce_bin

end

class Range
  def %(n, &b) = b ? step(n, &b) : __aseq(:%, n)
end

module Enumerable
  # Chunks that start at (slice_before) / end at (slice_after) an element matching the pattern or block.
  def slice_before(*pat, &b)
    if b
      raise ArgumentError, "wrong number of arguments (given #{pat.size}, expected 0)" unless pat.empty?
    else
      raise ArgumentError, "wrong number of arguments (given #{pat.size}, expected 1)" unless pat.size == 1
      pat = pat[0]
      b = proc { |x| pat === x }
    end
    src = self
    lazy = Enumerator.const_defined?(:Lazy) && is_a?(Enumerator::Lazy)
    r = Enumerator.new do |y|
      cur = nil
      src.each do |__pv|
        x = __pv
        if cur && b.call(x)
          y << cur
          cur = [x]
        else
          (cur ||= []) << x
        end
      end
      y << cur if cur
    end
    lazy ? r.lazy : r
  end

  def slice_after(*pat, &b)
    if b
      raise ArgumentError, "both pattern and block are given" unless pat.empty?
    else
      raise ArgumentError, "wrong number of arguments (given #{pat.size}, expected 1)" unless pat.size == 1
      pat = pat[0]
      b = proc { |x| pat === x }
    end
    src = self
    lazy = Enumerator.const_defined?(:Lazy) && is_a?(Enumerator::Lazy)
    r = Enumerator.new do |y|
      cur = nil
      src.each do |__pv|
        x = __pv
        (cur ||= []) << x
        if b.call(x)
          y << cur
          cur = nil
        end
      end
      y << cur if cur
    end
    lazy ? r.lazy : r
  end

  def slice_when(&b)
    raise ArgumentError, "tried to create Proc object without a block" unless b
    src = self
    # Lazy#slice_when / chunk_while stay lazy (an infinite source would never end otherwise).
    lazy = Enumerator.const_defined?(:Lazy) && is_a?(Enumerator::Lazy)
    r = Enumerator.new do |y|
      cur = nil
      prev = nil
      src.each do |__pv|
        x = __pv
        if cur.nil?
          cur = [x]
        elsif b.call(prev, x)
          y << cur
          cur = [x]
        else
          cur << x
        end
        prev = x
      end
      y << cur if cur
    end
    lazy ? r.lazy : r
  end

  def chunk_while(&b)
    raise ArgumentError, "tried to create Proc object without a block" unless b
    slice_when { |x, y| !b.call(x, y) }
  end

  def chunk(&b)
    return to_enum(:chunk) unless b
    src = self
    Enumerator.new do |y|
      key = nil
      cur = nil
      src.each do |__pv|
        x = __pv
        k = b.call(x)
        if k.nil? || k == :_separator
          y << [key, cur] if cur
          cur = nil
        elsif k == :_alone
          y << [key, cur] if cur
          cur = nil
          y << [:_alone, [x]]
        elsif k.is_a?(Symbol) && k.to_s.start_with?("_")
          raise RuntimeError, "symbols beginning with an underscore are reserved"
        elsif cur && key == k
          cur << x
        else
          y << [key, cur] if cur
          key = k
          cur = [x]
        end
      end
      y << [key, cur] if cur
    end
  end

  def entries
    to_a
  end

  def compact
    a = []
    each { |__pv| a << __pv unless __pv.nil? }
    a
  end

  # (without a block a Regexp does not set `$~`, as CRuby)
  def grep(pat)
    unless block_given?
      return select { |x| (String === x || Symbol === x) && pat.match?(x) } if Regexp === pat
      return select { |x| pat === x }
    end
    a = []
    each { |__pv| a << yield(__pv) if pat === __pv }
    a
  end

  def grep_v(pat)
    unless block_given?
      return reject { |x| (String === x || Symbol === x) && pat.match?(x) } if Regexp === pat
      return reject { |x| pat === x }
    end
    a = []
    each { |__pv| a << yield(__pv) unless pat === __pv }
    a
  end

  def partition
    return __enum(:partition, :size) unless block_given?
    t = []
    f = []
    each { |__pv| yield(__pv) ? t << __pv : f << __pv }
    [t, f]
  end

  def find_index(*args)
    return __enum(:find_index, nil) if args.empty? && !block_given?
    i = -1
    if args.empty?
      each { |__mv| i += 1; return i if yield(__mv) }
    else
      each { |__pv| i += 1; return i if __pv == args[0] }
    end
    nil
  end

  def none?(pat = (np = true))
    if !np
      each { |__pv| return false if pat === __pv }
    elsif block_given?
      each { |__mv| return false if yield(__mv) }
    else
      each { |__pv| return false if __pv }
    end
    true
  end

  def one?(pat = (np = true))
    n = 0
    if !np
      each { |__pv| n += 1 if pat === __pv; return false if n > 1 }
    elsif block_given?
      each { |__mv| n += 1 if yield(__mv); return false if n > 1 }
    else
      each { |__pv| n += 1 if __pv; return false if n > 1 }
    end
    n == 1
  end

  def member?(v)
    include?(v)
  end

  def take_while
    a = []
    each do |__mv|
      return a unless yield(__mv)
      a << __mv
    end
    a
  end

  def drop_while
    a = []
    dropping = true
    each do |__pv|
      dropping = false if dropping && !yield(__pv)
      a << __pv unless dropping
    end
    a
  end

  def minmax_by
    return __enum(:minmax_by, :size) unless block_given?
    xs = []
    ks = []
    each { |__pv| xs << __pv; ks << yield(__pv) }
    __minmax_by(xs, ks)
  end

  def reverse_each
    return __enum(:reverse_each, :size) unless block_given?
    to_a.reverse.each { |x| yield x }
    self
  end

  def each_cons(n)
    n = __conv(n, 3)
    return __enum(:each_cons, ->(k) { __conses(k) }, n) unless block_given?
    window = []
    each do |__pv|
      window << __pv
      window.shift if window.size > n
      yield window.dup if window.size == n
    end
    self
  end

  def group_by
    return __enum(:group_by, :size) unless block_given?
    h = {}
    each do |__pv|
      x = __pv
      k = yield(x)
      if h.key?(k)
        h[k] << x
      else
        h[k] = [x]
      end
    end
    h
  end

  def tally(h = {})
    h = __conv(h, 4)
    h.__send__(:__check_frozen)
    each { |__pv| __tally_up(h, __pv) }
    h
  end

  def each_entry
    return __enum(:each_entry, :size) unless block_given?
    each { |__pv| yield __pv }
    self
  end

  def __conses(n)
    return nil unless respond_to?(:size)
    s = size - n + 1
    s < 0 ? 0 : s
  end
end

class Numeric
  def abs = self < 0 ? -self : self
  alias magnitude abs
  # Generic Numeric methods for subclasses; Integer / Float / Rational / Complex keep their own.
  def +@ = self
  def -@
    x, y = coerce(0)
    x - y
  end
  def <=>(o) = equal?(o) ? 0 : nil
  def zero? = self == 0
  def positive? = self > 0
  def negative? = self < 0
  def finite? = true
  def infinite? = nil
  def div(o)
    raise ZeroDivisionError, "divided by 0" if o == 0
    (self / o).floor
  end
  def modulo(y) = self - y * div(y)
  alias % modulo
  def divmod(y) = [div(y), self % y]
  def remainder(y)
    z = self % y
    if z != 0 && ((self < 0 && y > 0) || (self > 0 && y < 0))
      return self if Float === y && y.infinite?
      return z - y
    end
    z
  end
  def fdiv(y) = Float(self) / y
  def quo(y)
    return fdiv(y) if Float === y
    Rational(self) / y
  end
  def floor(*a) = Float(self).floor(*a)
  def ceil(*a) = Float(self).ceil(*a)
  def round(*a, **k) = Float(self).round(*a, **k)
  def truncate(*a) = Float(self).truncate(*a)
  def numerator = to_r.numerator
  def denominator = to_r.denominator
  def coerce(o)
    return [o, self] if o.class == self.class
    [Float(o), Float(self)]
  end
end

class Array
  def fetch_values(*idx, &blk) = idx.map { |i| fetch(i, &blk) }

  def combination(n)
    return __enum(:combination, (n < 0 || n > size ? 0 : (0...n).inject(1) { |r, i| r * (size - i) / (i + 1) }), n) unless block_given?
    a = dup
    if n == 0
      yield []
    elsif n > 0 && n <= a.size
      __comb(a, n, 0, []) { |c| yield c }
    end
    self
  end

  def __comb(a, n, from, cur, &b)
    return b.call(cur.dup) if cur.size == n
    from.upto(a.size - (n - cur.size)) do |i|
      cur.push(a[i])
      __comb(a, n, i + 1, cur, &b)
      cur.pop
    end
  end
  private :__comb

  def permutation(n = nil)
    return __enum(:permutation, (m = n || size; m < 0 || m > size ? 0 : (0...m).inject(1) { |r, i| r * (size - i) }), n) unless block_given?
    a = dup
    n = a.size if n.nil?
    if n == 0
      yield []
    elsif n > 0 && n <= a.size
      __perm(a, n, [], [false] * a.size) { |c| yield c }
    end
    self
  end

  def __perm(a, n, cur, used, &b)
    return b.call(cur.dup) if cur.size == n
    a.size.times do |i|
      next if used[i]
      used[i] = true
      cur.push(a[i])
      __perm(a, n, cur, used, &b)
      cur.pop
      used[i] = false
    end
  end
  private :__perm

  def bsearch_index
    return __enum(:bsearch_index, nil) unless block_given?
    lo = 0
    hi = size
    found = nil
    while lo < hi
      mid = (lo + hi) / 2
      v = yield(self[mid])
      if v == true
        found = mid
        hi = mid
      elsif v == false || v.nil?
        lo = mid + 1
      elsif v.is_a?(Numeric)
        return mid if v == 0
        v < 0 ? hi = mid : lo = mid + 1
      else
        raise TypeError, "wrong argument type #{v.class} (must be numeric, true, false or nil)"
      end
    end
    found
  end

  def bsearch(&b)
    return __enum(:bsearch, nil) unless b
    i = bsearch_index(&b)
    i && self[i]
  end

  def rfind(ifnone = nil)
    return __enum(:rfind, nil) unless block_given?
    i = size
    while i > 0
      i -= 1
      x = self[i]
      return x if yield(x)
    end
    ifnone&.call
  end

  def self.try_convert(o)
    __check_array_type(o)
  end

  def assoc(k)
    each { |x| x = Array.try_convert(x) and x.size > 0 and x[0] == k and return x }
    nil
  end

  def rassoc(v)
    each { |x| x = Array.try_convert(x) and x.size > 1 and x[1] == v and return x }
    nil
  end

  def delete_if(&b)
    return __enum(:delete_if, :size) unless b
    __check_frozen
    replace(reject(&b))
  end

  def reject!(&b)
    return __enum(:reject!, :size) unless b
    __check_frozen
    n = size
    delete_if(&b)
    n == size ? nil : self
  end

  def keep_if(&b)
    return __enum(:keep_if, :size) unless b
    __check_frozen
    replace(select(&b))
  end

  def select!(&b)
    return __enum(:select!, :size) unless b
    __check_frozen
    n = size
    keep_if(&b)
    n == size ? nil : self
  end

  def sort_by!(&b)
    return __enum(:sort_by!, :size) unless b
    __check_frozen
    replace(sort_by(&b))
  end

  def intersect?(o)
    o = [] + o # (converts with to_ary)
    # (as CRuby: `eql?` alone for small ones)
    return any? { |x| o.any? { |y| __eql_opt(x, y) } } if size <= 16 && o.size <= 16
    h = {}
    o.each { |x| h[x] = true }
    any? { |x| h.key?(x) }
  end

  def intersection(*os) = os.inject(self) { |a, o| a & o }
  def union(*os) = os.inject(self) { |a, o| a | o }
  def difference(*os) = os.inject(self) { |a, o| a - o }
end

class Hash
  def default_proc = __default_proc

  # CRuby's rb_hash_flatten: the pairs, flattened `level` deep (Array#flatten takes nil as all).
  def flatten(level = 1)
    raise TypeError, "no implicit conversion of nil into Integer" if level.nil?
    to_a.flatten(level)
  end

  # Copies the entries, the default (or default proc) and compare_by_identity of `other`.
  def replace(other)
    __check_frozen
    return self if equal?(other)
    raise RuntimeError, "can't replace hash during iteration" if __iterating?
    unless other.is_a?(Hash)
      raise TypeError, "no implicit conversion of #{other.nil? || other == true || other == false ? other.inspect : other.class} into Hash" unless other.respond_to?(:to_hash)
      other = other.to_hash
    end
    __take(other)
    pr = other.default_proc
    if pr
      self.default_proc = pr
    else
      self.default = other.default
    end
    self
  end

  def default_proc=(pr)
    __check_frozen
    unless pr.nil?
      raise TypeError, "wrong default_proc type #{pr.class} (expected Proc)" unless pr.is_a?(Proc)
      if pr.lambda? && pr.arity != 2 && (pr.arity >= 0 || pr.arity < -3)
        raise TypeError, "default_proc takes two arguments (2 for #{pr.arity})"
      end
    end
    __set_default_proc(pr)
    pr
  end
  def select!
    return __enum(:select!, :size) unless block_given?
    __check_frozen
    n = size
    __sweep(1) { |k, v| yield(k, v) }
    n == size ? nil : self
  end

  def reject!
    return __enum(:reject!, :size) unless block_given?
    __check_frozen
    n = size
    __sweep(0) { |k, v| yield(k, v) }
    n == size ? nil : self
  end

  def transform_values!
    return __enum(:transform_values!, :size) unless block_given?
    __check_frozen
    __sweep(2) { |_, v| yield(v) }
    self
  end

  # One pair after the other, as CRuby: the block sees the Hash half done.
  def transform_keys!(map = (none = true), &b)
    return __enum(:transform_keys!, :size) if none && !b
    map = none ? nil : __conv(map, 4)
    __check_frozen
    put = {}
    __sweep_pairs.each do |k, v|
      n = if map && map.__has(k) then map.__get(k) elsif b then b.call(k) else k end
      put.__has(k) || __del(k)
      __put(n, v)
      put.__put(n, nil)
    end
    self
  end

  private def __sweep_pairs
    a = []
    __sweep(3) { |k, v| a << [k, v] }
    a
  end

  def slice(*ks)
    h = __empty
    ks.each { |k| h.__pick(k, self) }
    h
  end

  def except(*ks)
    h = __copy
    ks.each { |k| h.delete(k) }
    h
  end

  def assoc(k)
    each { |kk, v| return [kk, v] if kk == k }
    nil
  end

  def rassoc(v)
    each { |k, x| return [k, x] if x.equal?(v) || x == v }
    nil
  end

  def delete_if
    return __enum(:delete_if, :size) unless block_given?
    __check_frozen
    __sweep(0) { |k, v| yield(k, v) }
    self
  end

  def keep_if
    return __enum(:keep_if, :size) unless block_given?
    __check_frozen
    __sweep(1) { |k, v| yield(k, v) }
    self
  end

  def transform_keys
    return __enum(:transform_keys, :size) unless block_given?
    h = {}
    each { |k, v| h[yield(k)] = v }
    h
  end

  def values_at(*keys)
    keys.map { |k| __aref(k) }
  end

  def <=(other)
    a, o = __dup0, __conv(other, 4).__dup0
    a.size <= o.size && a.__in?(o)
  end

  def <(other)
    a, o = __dup0, __conv(other, 4).__dup0
    a.size < o.size && a.__in?(o)
  end

  def >=(other)
    a, o = __dup0, __conv(other, 4).__dup0
    o.size <= a.size && o.__in?(a)
  end

  def >(other)
    a, o = __dup0, __conv(other, 4).__dup0
    o.size < a.size && o.__in?(a)
  end

  # Every entry is in `o`, with an equal value.
  def __in?(o)
    each { |k, v| return false unless o.key?(k) && ((w = o.fetch(k)).equal?(v) || w == v) }
    true
  end

  def fetch_values(*keys, &b)
    keys.map { |k| fetch(k, &b) }
  end

  def compact!
    __check_frozen
    n = size
    __sweep(0) { |_, v| nil.equal?(v) }
    n == size ? nil : self
  end

  def filter!
    return __enum(:filter!, :size) unless block_given?
    __check_frozen
    n = size
    __sweep(1) { |k, v| yield(k, v) }
    n == size ? nil : self
  end

  def to_hash = self

  def value?(x)
    __sweep(3) { |_, v| return true if v.equal?(x) || v == x }
    false
  end

  def has_value?(x)
    __sweep(3) { |_, v| return true if v.equal?(x) || v == x }
    false
  end

  def compact
    h = __dup
    h.__sweep(0) { |_, v| nil.equal?(v) }
    h
  end
end

class Enumerator
  class Product < Enumerator
    def self.new(*enums, **kw)
      raise ArgumentError, "unknown keyword: #{kw.keys.first.inspect}" unless kw.empty?
      o = allocate
      o.__send__(:__init, enums)
      o
    end

    def __init(enums) = @enums = enums

    undef_method :next, :peek, :next_values, :peek_values, :feed
    # Not an enumerator inside (CRuby's enumerator_ptr): with a block these raise (Chain differs without one, enumx.rb).
    # (one by one: this runs when a signal or `exit` first needs a class of this file, and the program may have
    # an `Array#each` of its own)
    def each_with_index(*a, &b) = b ? raise(TypeError, "wrong argument type product (expected enumerator)") : super
    def each_with_object(*a, &b) = b ? raise(TypeError, "wrong argument type product (expected enumerator)") : super
    def with_index(*a, &b) = b ? raise(TypeError, "wrong argument type product (expected enumerator)") : super
    def with_object(*a, &b) = b ? raise(TypeError, "wrong argument type product (expected enumerator)") : super

    def each(&blk)
      return to_enum(:each) { size } unless blk
      __prod(0, [], &blk)
      self
    end

    def __prod(i, acc, &blk)
      return blk.call(acc.dup) if i == @enums.size
      @enums[i].each_entry { |x| __prod(i + 1, acc + [x], &blk) }
    end
    private :__init, :__prod

    def size
      @enums.inject(1) do |n, e|
        return nil unless e.respond_to?(:size)
        s = e.size
        return s if s.nil?
        n * s
      end
    end

    def rewind
      @enums.reverse_each { |e| e.rewind if e.respond_to?(:rewind) }
      self
    end

    def inspect = "#<Enumerator::Product: #{@enums.inspect}>"
    alias to_s inspect
  end
end

class << Enumerator
  def product(*enums, **kw, &blk)
    e = Enumerator::Product.new(*enums, **kw)
    blk ? e.each(&blk) : e
  end
end

class Proc
  def >>(g)
    raise TypeError, "callable object is expected" unless g.respond_to?(:call)
    f = self
    if lambda?
      lambda { |*a, **kw, &b| g.call(f.call(*a, **kw, &b)) }
    else
      proc { |*a, **kw, &b| g.call(f.call(*a, **kw, &b)) }
    end
  end

  def <<(g)
    raise TypeError, "callable object is expected" unless g.respond_to?(:call)
    f = self
    if g.respond_to?(:lambda?) ? g.lambda? : true
      lambda { |*a, **kw, &b| f.call(g.call(*a, **kw, &b)) }
    else
      proc { |*a, **kw, &b| f.call(g.call(*a, **kw, &b)) }
    end
  end

  def curry(n = nil)
    arity = self.arity
    if lambda?
      req = arity < 0 ? -arity - 1 : arity
      if n
        raise ArgumentError, "wrong number of arguments (given #{n}, expected #{req})" if arity >= 0 ? n != arity : n < req
      end
    else
      req = arity < 0 ? -arity - 1 : arity
    end
    n ||= req
    __curry(n, [])
  end

  def __curry(n, acc)
    f = self
    lam = lambda?
    body = proc { |*a|
      all = acc + a
      all.size >= n ? f.call(*all) : f.__curry(n, all)
    }
    lam ? lambda(&body) : body
  end
end

class Method
  def >>(g)
    to_proc >> g
  end

  def <<(g)
    to_proc << g
  end

  def curry(n = nil)
    to_proc.curry(n)
  end
end

module Comparable
  def between?(min, max)
    __compare(min) >= 0 && __compare(max) <= 0
  end

  # (a Range as the only argument gives the bounds)
  def clamp(min, max = (r = min; min = __clamp_range(r); r.end))
    if !min.nil? && !max.nil? && min.__cmpint(min <=> max, max) > 0
      raise ArgumentError, "min argument must be less than or equal to max argument"
    end
    unless min.nil?
      c = __compare(min)
      return c == 0 ? self : min if c <= 0
    end
    return max if !max.nil? && __compare(max) > 0
    self
  end
end

class << Integer
  def sqrt(n)
    n = n.to_int unless n.is_a?(Integer)
    raise Math::DomainError, 'Numerical argument is out of domain - "isqrt"' if n < 0
    return n if n < 2
    x = 1 << ((n.bit_length + 1) / 2)
    while true
      y = (x + n / x) >> 1
      return x if y >= x
      x = y
    end
  end

  def try_convert(o)
    return o if o.is_a?(Integer)
    return nil unless o.respond_to?(:to_int)
    r = o.to_int
    return r if r.nil? || r.is_a?(Integer)
    raise TypeError, "can't convert #{o.class} into Integer (#{o.class}#to_int gives #{r.class})"
  end
end

class Integer
  def gcdlcm(o) = [gcd(o), lcm(o)]
end

# ---- rails1d (2026-12-24): small core methods railsbench's libraries call

class LoadError
  # CRuby sets it where `require` raises; here it is read back from the message `cannot load such file -- NAME`.
  def path
    return @path if defined?(@path)
    m = message
    m.start_with?("cannot load such file -- ") ? m["cannot load such file -- ".size..] : nil
  end
end

class Array
  def to_ary = self
end

class Thread
  def self.each_caller_location
    caller_locations(2).each { |l| yield l }
    nil
  end
end

class Fiber
  # Fiber storage: a Hash of the fiber (Fiber.new copies its parent's: fiber.rs).
  def self.[](key)
    s = __fiber_storage(Fiber.current)
    s && s[key]
  end

  def self.__fail(cls, msg) = raise(cls, msg)
  private_class_method :__fail

  def self.[]=(key, value)
    raise TypeError, "wrong argument type #{key.class} (expected Symbol)" unless key.is_a?(Symbol)
    f = Fiber.current
    s = __fiber_storage(f)
    __fiber_set_storage(f, s = {}) unless s
    if value.nil?
      s.delete(key)
    else
      s[key] = value
    end
    value
  end

  def storage
    Fiber.__send__ :__fail, ArgumentError, "Fiber storage can only be accessed from the Fiber it belongs to" unless equal?(Fiber.current)
    s = __fiber_storage(self)
    s && s.dup
  end

  def storage=(hash)
    Fiber.__send__ :__fail, ArgumentError, "Fiber storage can only be accessed from the Fiber it belongs to" unless equal?(Fiber.current)
    unless hash.nil?
      Fiber.__send__ :__fail, TypeError, "wrong argument type #{hash.class} (expected Hash)" unless hash.is_a?(Hash)
      hash.each_key { |k| Fiber.__send__ :__fail, TypeError, "wrong argument type #{k.class} (expected Symbol)" unless k.is_a?(Symbol) }
      Fiber.__send__ :__fail, FrozenError, "can't modify frozen Hash: #{hash.inspect}" if hash.frozen?
      hash = hash.dup
    end
    __fiber_set_storage(self, hash)
    hash
  end
end

module Process
  CLOCK_SYMS__ = {GETTIMEOFDAY_BASED_CLOCK_REALTIME: 0, TIME_BASED_CLOCK_REALTIME: 0, TIMES_BASED_CLOCK_MONOTONIC: 1,
                  GETRUSAGE_BASED_CLOCK_PROCESS_CPUTIME_ID: 2, TIMES_BASED_CLOCK_PROCESS_CPUTIME_ID: 2,
                  CLOCK_BASED_CLOCK_PROCESS_CPUTIME_ID: 2}.freeze

  def self.clock_getres(id, unit = :float_second)
    orig = id
    id = CLOCK_SYMS__[id] if id.is_a?(Symbol)
    raise Errno::EINVAL, "clock_getres(#{orig.inspect})" unless id.is_a?(Integer) && id >= 0 && id <= 7
    ns = id == 2 || id == 3 ? 1 : 1
    case unit
    when :float_second then ns / 1_000_000_000.0
    when :float_millisecond then ns / 1_000_000.0
    when :float_microsecond then ns / 1000.0
    when :second, :millisecond, :microsecond then 0
    when :nanosecond then ns
    when :hertz then 1_000_000_000.0 / ns
    else raise ArgumentError, "unexpected unit: #{unit}"
    end
  end

  def self.__clock_slow(id, unit)
    orig = id
    id = CLOCK_SYMS__[id] if id.is_a?(Symbol)
    raise Errno::EINVAL, "clock_gettime(#{orig.inspect})" unless id.is_a?(Integer)
    begin
      ns = __clock_ns(id)
    rescue Errno::EINVAL
      raise Errno::EINVAL, "clock_gettime(#{orig.inspect})"
    end
    case unit
    when :float_second then ns / 1_000_000_000.0
    when :float_millisecond then ns / 1_000_000.0
    when :float_microsecond then ns / 1000.0
    when :second then ns / 1_000_000_000
    when :millisecond then ns / 1_000_000
    when :microsecond then ns / 1000
    when :nanosecond then ns
    else raise ArgumentError, "unexpected unit: #{unit}"
    end
  end
end

module Kernel
  # test(cmd, file1, file2 = nil)
  private def test(cmd, a, b = nil)
    cmd = cmd.is_a?(Integer) ? cmd.chr : cmd.to_s[0]
    m = {"e" => :exist?, "d" => :directory?, "f" => :file?, "l" => :symlink?, "r" => :readable?, "R" => :readable_real?, "w" => :writable?, "W" => :writable_real?, "x" => :executable?, "X" => :executable_real?, "s" => :size?, "z" => :zero?, "o" => :owned?, "G" => :grpowned?, "p" => :pipe?, "S" => :socket?, "u" => :setuid?, "g" => :setgid?, "k" => :sticky?, "b" => :blockdev?, "c" => :chardev?, "M" => :mtime, "A" => :atime, "C" => :ctime}[cmd]
    return File.__send__(m, a) if m
    case cmd
    when "-" then File.identical?(a, b)
    when "=" then File.mtime(a) == File.mtime(b)
    when "<" then File.mtime(a) < File.mtime(b)
    when ">" then File.mtime(a) > File.mtime(b)
    else raise ArgumentError, "unknown command '#{cmd}'"
    end
  end
end

module GC
  # The keys garuby has a value for (it has one kind of collection, a copying one of everything; no minor collections).
  # CRuby's heap_live_slots and the like are not here: asking one with a Symbol is an ArgumentError.
  def self.stat(key = nil)
    count, allocated, live = __gc_stats
    h = {count: count, major_gc_count: count, minor_gc_count: 0, total_allocated_bytes: allocated, heap_live_bytes: live}
    case key
    when nil then h
    when Hash then key.update(h)
    when Symbol then h.fetch(key) { raise ArgumentError, "unknown key: #{key}" }
    else raise TypeError, "non-hash or symbol given"
    end
  end
end
