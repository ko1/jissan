# A minimal Time: now, at, to_i / to_f / usec / nsec, + / - / <=>, the civil fields and strftime.  Loaded at the first Time.now / Time.at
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
