# A minimal Time: now, at, utc / gm, to_i / to_f / usec / nsec / subsec, + / - / <=>, the civil fields, floor / ceil / round and strftime.  Loaded at the first Time class method call
# (Time.method_missing).  Always UTC (no time zone database); the zone is "UTC" and the offset +0000.
class Time
  include Comparable

  def self.now
    s, n = __time_now
    at(s, n)
  end

  def self.at(sec, nsec = 0)
    unless sec.is_a?(Integer)
      raise TypeError, "can't convert #{sec.class} into an exact number" unless sec.is_a?(Float)
      i = sec.floor
      nsec += ((sec - i) * 1_000_000_000).round
      sec = i
    end
    sec += nsec / 1_000_000_000
    t = allocate
    t.__set(sec, nsec % 1_000_000_000)
    t
  end

  MONTH_ABBR = %w[jan feb mar apr may jun jul aug sep oct nov dec].freeze

  # Time.utc(year, month = 1, day = 1, hour = 0, min = 0, sec = 0, usec = 0) (month: Integer, "1".."12" or "jan"..; sec may be Float).
  def self.utc(year, mon = nil, day = nil, hour = nil, min = nil, sec = nil, usec = nil)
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
    ns = 0
    if sec.is_a?(Float) || sec.is_a?(Rational)
      s = sec.floor
      ns = ((sec - s) * 1_000_000_000).round
      sec = s
    end
    sec = cv.(sec, 0, 0, 60)
    ns += usec.is_a?(Integer) ? usec * 1000 : (usec * 1000).round if usec
    y = mon <= 2 ? year - 1 : year
    era = y / 400
    yoe = y - era * 400
    doy = (153 * (mon > 2 ? mon - 3 : mon + 9) + 2) / 5 + day - 1
    doe = yoe * 365 + yoe / 4 - yoe / 100 + doy
    days = era * 146097 + doe - 719468
    at(days * 86400 + hour * 3600 + min * 60 + sec, ns)
  end

  class << self
    alias_method :gm, :utc
  end

  def __set(sec, nsec)
    @sec = sec
    @nsec = nsec
    @civil = nil
  end

  def to_i = @sec
  def to_f = @sec + @nsec / 1e9
  def nsec = @nsec
  def usec = @nsec / 1000

  def +(d)
    raise TypeError, "time + time?" if d.is_a?(Time)
    Time.at(@sec, @nsec + (d.is_a?(Integer) ? d * 1_000_000_000 : (d * 1e9).round))
  end

  def -(o)
    return (@sec - o.to_i) + (@nsec - o.nsec) / 1e9 if o.is_a?(Time)
    self + -o
  end

  def <=>(o) = o.is_a?(Time) ? [@sec, @nsec] <=> [o.to_i, o.nsec] : nil
  def eql?(o) = o.is_a?(Time) && (self <=> o) == 0
  def hash = [@sec, @nsec].hash

  def utc = self
  def gmtime = self
  def getutc = self
  def getgm = self
  def localtime(*) = self
  def getlocal(*) = self
  def utc? = true
  def utc_offset = 0
  def zone = "UTC"

  # [year, month, day, hour, min, sec, wday] (Howard Hinnant's civil_from_days).
  def __civil
    @civil ||= begin
      days, rem = @sec / 86400, @sec % 86400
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
  def gmt_offset = 0
  def gmtoff = 0
  def gmt? = true
  def sunday? = wday == 0
  def monday? = wday == 1
  def tuesday? = wday == 2
  def wednesday? = wday == 3
  def thursday? = wday == 4
  def friday? = wday == 5
  def saturday? = wday == 6
  def subsec = @nsec == 0 ? 0 : Rational(@nsec, 1_000_000_000)
  def to_a = [sec, min, hour, day, month, year, wday, __yday, false, "UTC"]

  def __yday
    cum = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334]
    y = year
    leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0
    cum[month - 1] + day + (leap && month > 2 ? 1 : 0)
  end

  def floor(nd = 0) = __round_to(nd) { |ns, u| ns / u * u }
  def ceil(nd = 0) = __round_to(nd) { |ns, u| (ns + u - 1) / u * u }
  def round(nd = 0) = __round_to(nd) { |ns, u| (ns + u / 2) / u * u }

  def __round_to(nd)
    raise ArgumentError, "negative ndigits given" if nd < 0
    return self if nd >= 9
    u = 10 ** (9 - nd)
    Time.at(@sec, yield(@nsec, u))
  end

  def asctime = strftime("%a %b %e %H:%M:%S %Y")
  def ctime = asctime

  # %Y %C %y %m %d %e %H %M %S %L %N %F %T %D %z %Z %s %% only (no flags, widths or names).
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
      f = fmt[i]
      i += 1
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
             when "z" then "+0000"
             when "Z" then "UTC"
             when "s" then @sec.to_s
             when "%" then "%"
             else "%" + f
             end
    end
    out
  end

  def to_s = strftime("%Y-%m-%d %H:%M:%S UTC")
  def inspect = @nsec == 0 ? to_s : strftime("%Y-%m-%d %H:%M:%S.") + @nsec.to_s.rjust(9, "0").sub(/0+\z/, "") + " UTC"
end
