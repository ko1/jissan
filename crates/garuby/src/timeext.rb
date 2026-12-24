# A minimal Time: now, at, new, utc / gm, to_i / to_f / usec / nsec / subsec, + / - / <=>, the civil fields, floor / ceil / round,
# xmlschema and strftime.  Loaded at the first Time class method call (Time.method_missing / Time.new).  No time zone database: the local time
# zone is UTC (CRuby with TZ unset on a UTC machine: "+0000", zone "UTC", utc? false); fixed offsets ("+09:00", Integer) and UTC are supported.
# @sec / @nsec: the UTC epoch; @rem: the part of a nanosecond (a Rational in [0, 1), 0 when exact); @mode: :utc, :local or :fixed; @off: the offset in seconds.
class Time
  include Comparable

  def self.now(**kw)
    s, n = __time_now
    __make(Rational(s * 1_000_000_000 + n, 1_000_000_000), kw[:in])
  end

  # An exact number (Integer / Rational) from an Integer, Float or Rational.
  def self.__exact(v)
    case v
    when Integer, Rational then v
    when Float then v == v.floor ? v.to_i : v.to_r
    else
      raise TypeError, "can't convert #{v.nil? ? "nil" : v.class} into an exact number" unless !v.nil? && !v.is_a?(String) && v.respond_to?(:to_int)
      v.to_int
    end
  end

  # A Time from the total seconds since the epoch (Integer or Rational); zone: nil (local), or the argument of in: / a zone.
  def self.__make(total, zone = nil, utc = false)
    mode, off = utc ? [:utc, 0] : __zone(zone)
    sec = total.floor
    t = allocate
    if total.is_a?(Integer)
      t.__set(sec, 0, 0, mode, off)
    else
      fr = (total - sec) * 1_000_000_000
      ns = fr.floor
      t.__set(sec, ns, fr == ns ? 0 : fr - ns, mode, off)
    end
    t
  end

  # [mode, offset] from nil / "Z" / "UTC" / "+09:00" / "A".."Z" / Integer.
  def self.__zone(z)
    case z
    when nil then [:local, 0]
    when Integer
      raise ArgumentError, "utc_offset out of range" unless z > -86400 && z < 86400
      [:fixed, z]
    when String
      if z == "Z" || z == "UTC"
        [:utc, 0]
      elsif (m = /\A([-+])(\d\d)(?::?(\d\d)(?::?(\d\d))?)?\z/.match(z))
        raise ArgumentError, "utc_offset out of range" if m[2].to_i > 23 || m[3].to_i > 59 || m[4].to_i > 59
        o = m[2].to_i * 3600 + m[3].to_i * 60 + m[4].to_i
        [:fixed, m[1] == "-" ? -o : o]
      elsif z.size == 1 && z =~ /[A-IK-Z]/
        c = z.ord
        o = c <= 73 ? c - 64 : c <= 77 ? c - 65 : c <= 89 ? 77 - c : 0
        o == 0 ? [:utc, 0] : [:fixed, o * 3600]
      else
        raise ArgumentError, "\"+HH:MM\", \"-HH:MM\", \"UTC\" or \"A\"..\"I\",\"K\"..\"Z\" expected for utc_offset: #{z}"
      end
    else
      z = z.respond_to?(:to_int) ? z.to_int : (raise TypeError, "can't convert #{z.class} into an exact number")
      __zone(z)
    end
  end

  # Time.at(sec, sub = nil, unit = :microsecond, in: nil)
  def self.at(sec, sub = nil, unit = :microsecond, **kw)
    if sec.is_a?(Time) && sub.nil?
      return __make(sec.__r, kw.key?(:in) ? kw[:in] : nil)
    end
    total = __exact(sec)
    if sub
      d = case unit
          when :millisecond then 1000
          when :microsecond, :usec then 1_000_000
          when :nanosecond, :nsec then 1_000_000_000
          else raise ArgumentError, "unexpected unit: #{unit}"
          end
      total += Rational(__exact(sub), d)
    end
    __make(total, kw[:in])
  end

  MONTH_ABBR = %w[jan feb mar apr may jun jul aug sep oct nov dec].freeze

  # [local total seconds (Integer or Rational)] from the civil arguments; month: Integer, "1".."12" or "jan"..; sec may be Float / Rational.
  def self.__civil_total(year, mon, day, hour, min, sec, usec)
    cv = ->(v, d, lo, hi, msg = "argument out of range") {
      next d if v.nil?
      if v.is_a?(String)
        v = Integer(v, 10) rescue raise(ArgumentError, "invalid value for Integer(): #{v.inspect}")
      end
      v = (v.respond_to?(:to_int) ? v.to_int : v.to_i) unless v.is_a?(Integer)
      raise ArgumentError, msg unless v >= lo && v <= hi
      v
    }
    year = Integer(year, 10) if year.is_a?(String)
    year = year.to_int unless year.is_a?(Integer)
    if mon.is_a?(String) && (i = MONTH_ABBR.index(mon.downcase))
      mon = i + 1
    else
      mon = cv.(mon, 1, 1, 12, "mon out of range")
    end
    day = cv.(day, 1, 1, 31)
    hour = cv.(hour, 0, 0, 24)
    min = cv.(min, 0, 0, 59)
    frac = 0
    if sec.is_a?(Float) || sec.is_a?(Rational)
      r = __exact(sec)
      sec = r.floor
      frac = r - sec
    end
    sec = cv.(sec, 0, 0, 60)
    frac += Rational(__exact(usec), 1_000_000) if usec
    y = mon <= 2 ? year - 1 : year
    era = y / 400
    yoe = y - era * 400
    doy = (153 * (mon > 2 ? mon - 3 : mon + 9) + 2) / 5 + day - 1
    doe = yoe * 365 + yoe / 4 - yoe / 100 + doy
    days = era * 146097 + doe - 719468
    days * 86400 + hour * 3600 + min * 60 + sec + frac
  end

  # Time.utc(year, month = 1, day = 1, hour = 0, min = 0, sec = 0, usec = 0)
  def self.utc(year, mon = nil, day = nil, hour = nil, min = nil, sec = nil, usec = nil)
    __make(__civil_total(year, mon, day, hour, min, sec, usec), nil, true)
  end

  class << self
    alias_method :gm, :utc
  end

  # (and the ten arguments of Time#to_a)
  def self.local(*a)
    raise ArgumentError, "wrong number of arguments (given #{a.size}, expected 1..8)" unless a.size.between?(1, 8) || a.size == 10
    a = a[0, 6].reverse if a.size == 10
    __make(__civil_total(a[0], a[1], a[2], a[3], a[4], a[5], a[6]), nil)
  end

  class << self
    alias_method :mktime, :local
  end

  # Time.new, Time.new(year, mon = nil, day = nil, hour = nil, min = nil, sec = nil, zone = nil, in: nil), Time.new("2000-01-02 03:04:05 +09:00")
  def self.new(*a, **kw)
    kw.each_key { |k| raise ArgumentError, "unknown keyword: #{k.inspect}" unless k == :in || k == :precision }
    raise ArgumentError, "wrong number of arguments (given #{a.size}, expected 0..7)" if a.size > 7
    return now(**kw) if a.empty?
    zone = kw[:in]
    year = a[0]
    if year.is_a?(String) && a.size == 1
      return __parse(year, zone)
    end
    if a.size == 7
      raise ArgumentError, "timezone argument given as positional and keyword arguments" if kw.key?(:in) && !kw[:in].nil?
      zone = a[6]
    end
    mode, off = __zone(zone)
    total = __civil_total(a[0], a[1], a[2], a[3], a[4], a[5], nil)
    __make(total - off, zone)
  end

  def self.__parse(s, zone)
    if s =~ /\A\s*(\d+)\s*\z/
      return new(Regexp.last_match(1).to_i, in: zone)
    end
    m = /\A\s*(\d{4,})-(\d\d)-(\d\d)(?:[ T](\d\d):(\d\d):(\d\d)(?:\.(\d+))?\s*(Z|UTC|[-+]\d\d(?::?\d\d(?::?\d\d)?)?)?)?\s*\z/.match(s)
    raise ArgumentError, "can't parse: #{s.inspect}" unless m
    raise ArgumentError, "no time information" unless m[4]
    sec = m[6].to_i
    sec = sec + Rational(m[7].to_i, 10**m[7].size) if m[7]
    z = m[8] || zone
    new(m[1].to_i, m[2].to_i, m[3].to_i, m[4].to_i, m[5].to_i, sec, z)
  end

  def __set(sec, nsec, rem = 0, mode = :local, off = 0)
    @sec = sec
    @nsec = nsec
    @rem = rem
    @mode = mode
    @off = off
    @civil = nil
  end

  # The exact seconds since the epoch.
  def __r
    return @sec if @nsec == 0 && @rem == 0
    Rational(@sec * 1_000_000_000 + @nsec, 1_000_000_000) + @rem / 1_000_000_000
  end

  def __derive(total)
    Time.__make(total, @mode == :utc ? "UTC" : @mode == :fixed ? @off : nil)
  end

  def to_i = @sec
  def tv_sec = @sec
  def to_f = @sec + @nsec / 1e9 + @rem.to_f / 1e9
  def to_r = __r.is_a?(Integer) ? Rational(__r, 1) : __r
  def nsec = @nsec
  def tv_nsec = @nsec
  def usec = @nsec / 1000
  def tv_usec = usec

  def +(d)
    raise TypeError, "time + time?" if d.is_a?(Time)
    __derive(__r + Time.__exact(d))
  end

  def -(o)
    return (__r - o.__r).to_f if o.is_a?(Time)
    __derive(__r - Time.__exact(o))
  end

  def <=>(o)
    return nil unless o.is_a?(Time)
    [@sec, @nsec, @rem] <=> [o.to_i, o.nsec, o.__rem]
  end
  def __rem = @rem
  def eql?(o) = o.is_a?(Time) && (self <=> o) == 0
  def hash = [@sec, @nsec, @rem].hash

  def utc
    return self if @mode == :utc # a frozen UTC Time too, as CRuby
    @mode = :utc
    @off = 0
    @civil = nil
    self
  end
  alias_method :gmtime, :utc
  def getutc = dup.utc
  alias_method :getgm, :getutc

  def localtime(zone = nil)
    @mode, @off = Time.__zone(zone)
    @civil = nil
    self
  end
  def getlocal(zone = nil) = dup.localtime(zone)

  def utc? = @mode == :utc
  alias_method :gmt?, :utc?
  def utc_offset = @off
  alias_method :gmt_offset, :utc_offset
  alias_method :gmtoff, :utc_offset
  def zone = @mode == :fixed ? nil : __ascii(+"UTC")
  def dst? = false
  alias_method :isdst, :dst?

  # The cache of `__civil` is filled first: a frozen Time cannot set it later.
  def freeze
    __civil
    super
  end

  # [year, month, day, hour, min, sec, wday] (Howard Hinnant's civil_from_days).
  def __civil
    @civil ||= begin
      t = @sec + @off
      days, rem = t / 86400, t % 86400
      z = days + 719468
      era = z / 146097
      doe = z - era * 146097
      yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365
      doy = doe - (365 * yoe + yoe / 4 - yoe / 100)
      mp = (5 * doy + 2) / 153
      d = doy - (153 * mp + 2) / 5 + 1
      m = mp < 10 ? mp + 3 : mp - 9
      y = yoe + era * 400 + (m <= 2 ? 1 : 0)
      [y, m, d, rem / 3600, rem % 3600 / 60, rem % 60, (days + 4) % 7]
    end
  end

  def year = __civil[0]
  def month = __civil[1]
  def mon = month
  def day = __civil[2]
  def mday = day
  def hour = __civil[3]
  def min = __civil[4]
  def sec = __civil[5]
  def wday = __civil[6]
  def yday = __yday
  def sunday? = wday == 0
  def monday? = wday == 1
  def tuesday? = wday == 2
  def wednesday? = wday == 3
  def thursday? = wday == 4
  def friday? = wday == 5
  def saturday? = wday == 6
  def subsec = @nsec == 0 && @rem == 0 ? 0 : Rational(@nsec, 1_000_000_000) + @rem / 1_000_000_000
  def to_a = [sec, min, hour, day, month, year, wday, __yday, false, zone]

  def deconstruct_keys(keys)
    raise TypeError, "wrong argument type #{keys.class} (expected Array or nil)" unless keys.nil? || keys.is_a?(Array)
    all = { year: year, month: month, day: day, yday: __yday, wday: wday, hour: hour, min: min, sec: sec, subsec: subsec, dst: false, zone: zone }
    return all if keys.nil?
    h = {}
    keys.each { |k| h[k] = all[k] if all.key?(k) }
    h
  end

  def __yday
    cum = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334]
    y = year
    leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0
    cum[month - 1] + day + (leap && month > 2 ? 1 : 0)
  end

  def floor(nd = 0) = __round_to(nd) { |x| x.floor }
  def ceil(nd = 0) = __round_to(nd) { |x| x.ceil }
  def round(nd = 0) = __round_to(nd) { |x| (x + Rational(1, 2)).floor }

  def __round_to(nd)
    nd = 0 if nd.nil?
    unless nd.is_a?(Integer)
      raise TypeError, "no implicit conversion of #{nd.class} into Integer" unless nd.respond_to?(:to_int)
      nd = nd.to_int
    end
    raise ArgumentError, "negative ndigits given" if nd < 0
    r = __r
    return self if r.is_a?(Integer)
    s = 10**nd
    __derive(Rational(yield(r * s), s))
  end

  def asctime = __ascii(strftime("%a %b %e %H:%M:%S %Y"))
  def ctime = asctime

  # "+0900" (colons 0), "+09:00" (1), "+09:00:00" (2).
  def __iso
    wd = (wday + 6) % 7 + 1
    wk = (__yday - wd + 10) / 7
    y = year
    weeks = lambda do |yy|
      jan1 = (Time.utc(yy, 1, 1).wday + 6) % 7 + 1
      jan1 == 4 || (jan1 == 3 && (yy % 4 == 0 && (yy % 100 != 0 || yy % 400 == 0))) ? 53 : 52
    end
    if wk < 1
      y -= 1
      wk = weeks.call(y)
    elsif wk > weeks.call(y)
      y += 1
      wk = 1
    end
    [y, wk]
  end

  def __zstr(colons)
    o = @off
    sign = o < 0 ? "-" : "+"
    o = o.abs
    h = (o / 3600).to_s.rjust(2, "0")
    m = (o % 3600 / 60).to_s.rjust(2, "0")
    s = (o % 60).to_s.rjust(2, "0")
    return "#{sign}#{h}" + (s != "00" ? ":#{m}:#{s}" : m != "00" ? ":#{m}" : "") if colons >= 3
    colons == 0 ? "#{sign}#{h}#{m}" : colons == 1 ? "#{sign}#{h}:#{m}" : "#{sign}#{h}:#{m}:#{s}"
  end

  # %Y %C %y %m %d %e %H %M %S %L %N %F %T %D %z %:z %::z %Z %s %% only (no other flags or widths).
  def strftime(fmt)
    fmt = String.try_convert(fmt) or raise TypeError, "no implicit conversion into String"
    out = +""
    i = 0
    while i < fmt.size
      c = fmt[i]
      i += 1
      if c != "%" || i >= fmt.size
        out << c
        next
      end
      colons = 0
      start = i
      while fmt[i] == ":" && i + 1 < fmt.size
        colons += 1
        i += 1
      end
      flags = +""
      while fmt[i] && "-0^#_".include?(fmt[i]) && i + 1 < fmt.size
        flags << fmt[i]
        i += 1
      end
      width = nil
      wtext = +""
      while fmt[i] && fmt[i] >= "0" && fmt[i] <= "9" && i + 1 < fmt.size
        width = (width || 0) * 10 + fmt[i].ord - 48
        wtext << fmt[i]
        i += 1
      end
      f = fmt[i]
      i += 1
      if colons > 0 && (f != "z" || width || !flags.empty?)
        out << "%" << fmt[start, i - start]
        next
      end
      if width && width > 2147483647
        raise ArgumentError, "invalid format: %" + flags + wtext + f if f == "%"
        out << "%" << flags << wtext << f
        next
      end
      if width && width > 3932160 && !(flags.include?("-") && !"NzcL".include?(f))
        raise Errno::ERANGE, "%" + flags + wtext + f
      end
      width = nil if width && width > 3932160
      if (f == "N" || f == "L") && !width.nil?
        d = @nsec.to_s.rjust(9, "0")
        out << (width <= 9 ? d[0, width] : d.ljust(width, "0"))
        next
      end
      if (!width.nil? || !flags.empty?) && !"YCymdeHMSjuwIlkLNFTDzZsnt%aAbBhpPcxXrRUWVGgv".include?(f)
        out << "%" << flags << wtext << f
        next
      end
      if !width.nil? || !flags.empty?
        v = strftime("%" + f)
        defs = {"d" => [2, "0"], "e" => [2, " "], "H" => [2, "0"], "M" => [2, "0"], "S" => [2, "0"], "m" => [2, "0"],
                "y" => [2, "0"], "Y" => [1, "0"], "C" => [2, "0"], "I" => [2, "0"], "k" => [2, " "], "l" => [2, " "], "j" => [3, "0"],
                "L" => [3, "0"], "u" => [1, "0"], "w" => [1, "0"], "U" => [2, "0"], "W" => [2, "0"], "V" => [2, "0"], "g" => [2, "0"], "G" => [1, "0"]}[f]
        if defs
          v = v.sub(/\A[0 ]+(?=.)/, "")
          pad = flags.include?("_") ? " " : flags.include?("0") ? "0" : defs[1]
          v = v.rjust(width || defs[0], pad) unless flags.include?("-")
        else
          v = v.upcase if flags.include?("^")
          v = (f == "p" || f == "Z" ? v.downcase : v.upcase) if flags.include?("#")
          v = v.rjust(width, flags.include?("0") ? "0" : " ") if width && (!flags.include?("-") || "Nzcv".include?(f))
        end
        out << v
        next
      end
      out << case f
             when "Y" then year.to_s
             when "C" then (year / 100).to_s.rjust(2, "0")
             when "y" then (year % 100).to_s.rjust(2, "0")
             when "j" then __yday.to_s.rjust(3, "0")
             when "a" then %w[Sun Mon Tue Wed Thu Fri Sat][wday]
             when "A" then %w[Sunday Monday Tuesday Wednesday Thursday Friday Saturday][wday]
             when "b", "h" then %w[Jan Feb Mar Apr May Jun Jul Aug Sep Oct Nov Dec][month - 1]
             when "B" then %w[January February March April May June July August September October November December][month - 1]
             when "u" then (wday == 0 ? 7 : wday).to_s
             when "w" then wday.to_s
             when "I" then ((hour + 11) % 12 + 1).to_s.rjust(2, "0")
             when "p" then hour < 12 ? "AM" : "PM"
             when "m" then month.to_s.rjust(2, "0")
             when "d" then day.to_s.rjust(2, "0")
             when "e" then day.to_s.rjust(2, " ")
             when "H" then hour.to_s.rjust(2, "0")
             when "M" then min.to_s.rjust(2, "0")
             when "S" then sec.to_s.rjust(2, "0")
             when "L" then (@nsec / 1_000_000).to_s.rjust(3, "0")
             when "N" then @nsec.to_s.rjust(9, "0")
             when "F" then strftime("%Y-%m-%d")
             when "T" then strftime("%H:%M:%S")
             when "D" then strftime("%m/%d/%y")
             when "z" then __zstr(colons)
             when "Z" then zone.to_s
             when "s" then @sec.to_s
             when "%" then "%"
             when "G" then __iso[0].to_s
             when "g" then (__iso[0] % 100).to_s.rjust(2, "0")
             when "V" then __iso[1].to_s.rjust(2, "0")
             when "v" then strftime("%e-%^b-%4Y")
             when "n" then "\n"
             when "t" then "\t"
             when "k" then hour.to_s.rjust(2, " ")
             when "l" then ((hour + 11) % 12 + 1).to_s.rjust(2, " ")
             when "P" then hour < 12 ? "am" : "pm"
             when "c" then strftime("%a %b %e %H:%M:%S %Y")
             when "x" then strftime("%m/%d/%y")
             when "X" then strftime("%H:%M:%S")
             when "r" then strftime("%I:%M:%S %p")
             when "R" then strftime("%H:%M")
             when "U" then ((__yday - 1 + 7 - wday) / 7).to_s.rjust(2, "0")
             when "W" then ((__yday - 1 + 7 - (wday + 6) % 7) / 7).to_s.rjust(2, "0")
             else "%" + f
             end
    end
    out
  end

  # "2000-01-02T03:04:05[.fraction (ndigits)]Z" or "+09:00".
  def xmlschema(ndigits = 0)
    s = strftime("%Y-%m-%dT%H:%M:%S")
    s = year.to_s.rjust(4, "0") + s[s.index("-", 1)..] if year.between?(0, 999)
    s << "." << (subsec * 10**ndigits).floor.to_s.rjust(ndigits, "0") if ndigits > 0
    __ascii(s << (@mode == :utc ? "Z" : __zstr(1)))
  end
  alias_method :iso8601, :xmlschema

  def to_s = __ascii(@mode == :utc ? strftime("%Y-%m-%d %H:%M:%S UTC") : strftime("%Y-%m-%d %H:%M:%S %z"))

  def inspect
    base = strftime("%Y-%m-%d %H:%M:%S")
    sub = subsec
    if sub != 0
      base << (@rem == 0 ? "." + @nsec.to_s.rjust(9, "0").sub(/0+\z/, "") : " #{sub}")
    end
    __ascii(base << (@mode == :utc ? " UTC" : " " + strftime("%z")))
  end
end
