# String#unpack, String#unpack1, loaded at the first call of either (the stubs are in structs.rs; Array#pack: pack.rs).
# A String result is BINARY, but for the digits of `B` and `H` (US-ASCII).
module PackImpl
  HEXL = "0123456789abcdef".bytes

  def self.str(a) = a.__send__(:__pack, "C*")

  def self.nm(x)
    x.nil? ? "nil" : x == true ? "true" : x == false ? "false" : x.class.to_s
  end

  def self.parse(fmt)
    raise TypeError, "no implicit conversion of #{nm(fmt)} into String" unless fmt.is_a?(String)
    b = fmt.bytes
    i = 0
    n = b.size
    r = []
    while i < n
      c = b[i]
      i += 1
      next if c == 32 || (c >= 9 && c <= 13)
      if c == 35
        i += 1 while i < n && b[i] != 10
        next
      end
      t = c.chr
      mods = ""
      while i < n && (b[i] == 95 || b[i] == 33 || b[i] == 60 || b[i] == 62)
        mods << b[i].chr
        i += 1
      end
      unless mods.empty?
        unless "sSiIlLqQjJ".include?(t) || (mods == "!" && "xX@".include?(t))
          raise ArgumentError, "'#{mods[0]}' allowed only after types sSiIlLqQjJ"
        end
        raise RangeError, "Can't use both '<' and '>'" if mods.include?("<") && mods.include?(">")
      end
      cnt = nil
      if i < n && b[i] == 42
        cnt = :star
        i += 1
      elsif i < n && b[i] >= 48 && b[i] <= 57
        cnt = 0
        while i < n && b[i] >= 48 && b[i] <= 57
          raise RangeError, "pack length too big" if cnt > 0x1fffffffffffffff / 10 - 1
          cnt = cnt * 10 + b[i] - 48
          i += 1
        end
      end
      r << [t, mods, cnt]
    end
    r
  end

  # [size, signed, big endian] of an integer directive, or nil.
  def self.intinfo(t, mods)
    nat = mods.include?("_") || mods.include?("!")
    big = mods.include?(">")
    case t
    when "C" then [1, false, false]
    when "c" then [1, true, false]
    when "S" then [2, false, big]
    when "s" then [2, true, big]
    when "n" then [2, false, true]
    when "v" then [2, false, false]
    when "I" then [4, false, big]
    when "i" then [4, true, big]
    when "L" then [nat ? 8 : 4, false, big]
    when "l" then [nat ? 8 : 4, true, big]
    when "N" then [4, false, true]
    when "V" then [4, false, false]
    when "Q", "J" then [8, false, big]
    when "q", "j" then [8, true, big]
    end
  end

  # [size, big endian] of a float directive, or nil.
  def self.fltinfo(t)
    case t
    when "e" then [4, false]
    when "g" then [4, true]
    when "E" then [8, false]
    when "G" then [8, true]
    when "f", "F" then [4, false]
    when "d", "D" then [8, false]
    end
  end

  def self.dec64(bs, from, strict)
    r = []
    acc = 0
    nb = 0
    pads = 0
    i = from
    while i < bs.size
      c = bs[i]
      i += 1
      v = if c >= 65 && c <= 90 then c - 65
          elsif c >= 97 && c <= 122 then c - 71
          elsif c >= 48 && c <= 57 then c + 4
          elsif c == 43 then 62
          elsif c == 47 then 63
          end
      if v.nil?
        raise ArgumentError, "invalid base64" if strict
        if c == 61 && !strict
          break
        end
        next
      end
      raise ArgumentError, "invalid base64" if strict && pads > 0
      acc = (acc << 6) | v
      nb += 1
      if nb == 4
        r << ((acc >> 16) & 255) << ((acc >> 8) & 255) << (acc & 255)
        acc = 0
        nb = 0
      end
    end
    if strict
      raise ArgumentError, "invalid base64" if nb == 1
    end
    if nb == 2
      r << ((acc >> 4) & 255)
    elsif nb == 3
      r << ((acc >> 10) & 255) << ((acc >> 2) & 255)
    end
    r
  end

  def self.strict64(bs)
    n = bs.size
    raise ArgumentError, "invalid base64" if n % 4 != 0
    raise ArgumentError, "invalid base64" unless bs.all? { |c| (c >= 65 && c <= 90) || (c >= 97 && c <= 122) || (c >= 48 && c <= 57) || c == 43 || c == 47 || c == 61 }
    pads = 0
    pads += 1 if n > 0 && bs[n - 1] == 61
    pads += 1 if n > 1 && bs[n - 2] == 61
    raise ArgumentError, "invalid base64" if bs[0, n - pads].include?(61)
    if pads > 0
      last = bs[n - pads - 1]
      v = last >= 65 && last <= 90 ? last - 65 : last >= 97 && last <= 122 ? last - 71 : last >= 48 && last <= 57 ? last + 4 : last == 43 ? 62 : 63
      raise ArgumentError, "invalid base64" if pads == 2 && (v & 15) != 0
      raise ArgumentError, "invalid base64" if pads == 1 && (v & 3) != 0
    end
    dec64(bs[0, n - pads], 0, false)
  end

  def self.unpack(str, fmt, offset, one)
    dirs = parse(fmt)
    bs = str.bytes
    n = bs.size
    offset += n if offset < 0
    raise ArgumentError, "offset outside of string" if offset < 0 || offset > n
    pos = offset
    r = []
    dirs.each do |t, mods, cnt|
      break if one && !r.empty?
      ii = intinfo(t, mods)
      if ii
        sz, signed, big = ii
        avail = (n - pos) / sz
        want = cnt.nil? ? 1 : cnt == :star ? avail : cnt
        take = want < avail ? want : avail
        take.times do
          v = 0
          neg = signed && (bs[big ? pos : pos + sz - 1] & 0x80) != 0
          sz.times do |k|
            b = bs[big ? pos + k : pos + sz - 1 - k]
            v = (v << 8) | (neg ? 255 - b : b)
          end
          v = -v - 1 if neg
          r << v
          pos += sz
        end
        raise NoMemoryError, "failed to allocate memory" if want - take > 0x10000000
        (want - take).times { r << nil } unless cnt == :star
        next
      end
      fi = fltinfo(t)
      if fi
        sz, big = fi
        avail = (n - pos) / sz
        want = cnt.nil? ? 1 : cnt == :star ? avail : cnt
        take = want < avail ? want : avail
        take.times do
          s = bs[pos, sz]
          s = s.reverse if big
          r << PackImpl.str(s).__send__(:__bytes_float)
          pos += sz
        end
        raise NoMemoryError, "failed to allocate memory" if want - take > 0x10000000
        (want - take).times { r << nil } unless cnt == :star
        next
      end
      case t
      when "a", "A", "Z"
        len = cnt.nil? ? 1 : cnt == :star ? n - pos : cnt
        len = n - pos if len > n - pos
        s = bs[pos, len]
        if t == "A"
          s.pop while !s.empty? && (s.last == 32 || s.last == 0)
          pos += len
        elsif t == "Z"
          z = s.index(0)
          if z
            s = s[0, z]
            pos += cnt == :star ? z + 1 : len
          else
            pos += len
          end
        else
          pos += len
        end
        r << PackImpl.str(s)
      when "B", "b"
        len = cnt.nil? ? 1 : cnt == :star ? (n - pos) * 8 : cnt
        len = (n - pos) * 8 if len > (n - pos) * 8
        s = []
        len.times do |i|
          byte = bs[pos + i / 8]
          s << (t == "B" ? (byte >> (7 - i % 8)) & 1 : (byte >> (i % 8)) & 1) + 48
        end
        pos += (len + 7) / 8
        r << __ascii(PackImpl.str(s))
      when "H", "h"
        len = cnt.nil? ? 1 : cnt == :star ? (n - pos) * 2 : cnt
        len = (n - pos) * 2 if len > (n - pos) * 2
        s = []
        len.times do |i|
          byte = bs[pos + i / 2]
          nib = (t == "H") == (i % 2 == 0) ? byte >> 4 : byte & 15
          s << HEXL[nib]
        end
        pos += (len + 1) / 2
        r << __ascii(PackImpl.str(s))
      when "U"
        k = 0
        while pos < n && (cnt == :star || k < (cnt.nil? ? 1 : cnt))
          c = bs[pos]
          if c < 0x80 then len = 1; cp = c
          elsif c >= 0xc0 && c < 0xe0 then len = 2; cp = c & 0x1f
          elsif c >= 0xe0 && c < 0xf0 then len = 3; cp = c & 0x0f
          elsif c >= 0xf0 && c < 0xf8 then len = 4; cp = c & 0x07
          elsif c >= 0xf8 && c < 0xfc then len = 5; cp = c & 0x03
          elsif c >= 0xfc && c < 0xfe then len = 6; cp = c & 0x01
          else raise ArgumentError, "malformed UTF-8 character"
          end
          raise ArgumentError, "malformed UTF-8 character (expected #{len} bytes, given #{n - pos} bytes)" if pos + len > n
          (1...len).each do |j|
            raise ArgumentError, "malformed UTF-8 character" if (bs[pos + j] & 0xc0) != 0x80
            cp = (cp << 6) | (bs[pos + j] & 0x3f)
          end
          r << cp
          pos += len
          k += 1
        end
      when "w"
        k = 0
        while pos < n && (cnt == :star || k < (cnt.nil? ? 1 : cnt))
          v = 0
          done = false
          while pos < n
            c = bs[pos]
            pos += 1
            v = (v << 7) | (c & 0x7f)
            if c < 0x80
              done = true
              break
            end
          end
          break unless done
          r << v
          k += 1
        end
      when "m"
        rest = bs[pos..-1]
        r << PackImpl.str(cnt == 0 ? strict64(rest) : dec64(rest, 0, false))
        pos = n
      when "u"
        out = []
        while pos < n
          l = bs[pos]
          break if l.nil? || l <= 32 || l > 96
          l = (l - 32) & 63
          pos += 1
          line = []
          while pos < n && bs[pos] != 10
            line << ((bs[pos] - 32) & 63)
            pos += 1
          end
          pos += 1 if pos < n
          bytes = []
          i = 0
          while i < line.size
            a = line[i]
            b = line[i + 1] || 0
            c = line[i + 2] || 0
            d = line[i + 3] || 0
            bytes << ((a << 2) | (b >> 4)) << (((b & 15) << 4) | (c >> 2)) << (((c & 3) << 6) | d)
            i += 4
          end
          out.concat(bytes[0, l])
        end
        pos = n
        r << PackImpl.str(out)
      when "M"
        out = []
        while pos < n
          c = bs[pos]
          if c == 61
            if pos + 1 < n && bs[pos + 1] == 10
              pos += 2
            elsif pos + 2 < n && bs[pos + 1] == 13 && bs[pos + 2] == 10
              pos += 3
            else
              h = bs[pos + 1]
              l = bs[pos + 2]
              hv = h && (h >= 48 && h <= 57 ? h - 48 : h >= 65 && h <= 70 ? h - 55 : h >= 97 && h <= 102 ? h - 87 : nil)
              lv = l && (l >= 48 && l <= 57 ? l - 48 : l >= 65 && l <= 70 ? l - 55 : l >= 97 && l <= 102 ? l - 87 : nil)
              if hv && lv
                out << ((hv << 4) | lv)
                pos += 3
              else
                out << c
                pos += 1
              end
            end
          else
            out << c
            pos += 1
          end
        end
        pos = n
        r << PackImpl.str(out)
      when "x"
        k = cnt.nil? ? 1 : cnt == :star ? n - pos : cnt
        if mods == "!"
          raise RangeError, "invalid alignment" if k == 0
          k = (k - pos % k) % k
        end
        raise ArgumentError, "x outside of string" if k > n - pos
        pos += k
      when "X"
        k = cnt.nil? ? 1 : cnt == :star ? 0 : cnt
        if mods == "!"
          raise RangeError, "invalid alignment" if k == 0
          k = pos % k
        end
        raise ArgumentError, "X outside of string" if k > pos
        pos -= k
      when "@"
        k = cnt.nil? ? 1 : cnt == :star ? 0 : cnt
        raise ArgumentError, "@ outside of string" if k > n
        pos = k
      when "p", "P"
        raise NotImplementedError, "unpack(#{t}) (pointers) is not implemented"
      else
        raise ArgumentError, "unknown unpack directive '#{t}' in '#{fmt}'"
      end
    end
    r
  end
end

class String
  def unpack(fmt, offset: 0)
    r = PackImpl.unpack(self, fmt, offset, false)
    return r unless block_given?
    r.each { |x| yield x }
    nil
  end

  def unpack1(fmt, offset: 0)
    PackImpl.unpack(self, fmt, offset, true)[0]
  end
end
