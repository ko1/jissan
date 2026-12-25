# The Unicode tables of the Regexp engine, from CRuby's enc/unicode/<version>/{name2ctype,casefold}.h:
#   ruby tools/gen_regexp_uni.rb ~/ruby/src/master/enc/unicode/18.0.0 crates/garuby/src/regexp/uni.bin
# The format is read by crates/garuby/src/regexp/uni.rs.  Numbers are LEB128 but the first five (u32 LE:
# the offsets of the names, the properties' offsets, the ranges, the foldings, and the number of properties).
dir, out = ARGV
abort "usage: #{$0} DIR OUT" unless out
cpp = `cc -E -P -DUSE_UNICODE_PROPERTIES -DUSE_UNICODE_AGE_PROPERTIES -Doffsetof=off #{dir}/name2ctype.h`
abort "cc -E failed" unless $?.success?

def num(n)
  b = []
  begin
    x = n & 127
    n >>= 7
    b << (n > 0 ? x | 128 : x)
  end while n > 0
  b.pack("C*")
end

ranges = {}
cpp.scan(/OnigCodePoint (CR_\w+)\[\] = \{([^}]*)\}/) do |name, body|
  v = body.scan(/0x\h+|\d+/).map { |x| Integer(x) }
  n = v.shift
  abort "#{name}: #{n} ranges, #{v.size} numbers" unless v.size == 2 * n
  ranges[name] = v.each_slice(2).to_a
end
props = cpp[/CodeRanges\[\] = \{([^}]*)\}/, 1].scan(/CR_\w+/)
missing = props - ranges.keys
abort "no ranges: #{missing}" unless missing.empty?

pool = cpp.scan(/char uniname2ctype_pool_str(\d+)\[sizeof\("([^"]+)"\)\]/).to_h
names = cpp.scan(/uniname2ctype_pool_str(\d+)\)\s*,\s*(\d+)\s*\}/).map { |s, c| [pool.fetch(s), c.to_i] }.sort
abort "#{names.size} names of #{pool.size}" unless names.size == pool.size && names.size > 800
abort "a property is out of range" unless names.all? { |_, c| c < props.size }

names_bin = num(names.size) + names.map { |n, c| num(n.size) + n + num(c) }.join
offsets, data, seen = [], "".b, {}
props.each do |p|
  r = ranges[p]
  offsets << (seen[r] ||= begin
    at = data.bytesize
    prev = 0
    data << num(r.size)
    r.each { |a, b| abort "#{p}: not sorted" if a < prev; data << num(a - prev) << num(b - a); prev = b }
    at
  end)
end

# The foldings, in the order of the tables (the order of the alternatives they make).
src = File.read("#{dir}/casefold.h")
table = lambda do |name|
  body = src[/#{name}_Table\[\] = \{\n(.*?)\n\};/m, 1] or abort "no #{name}"
  body.lines.grep(/^\s*\{/).map do |l|
    l =~ /\{(?:\{([^}]*)\}|(0x\h+)),\s*\{(\d+)[^,]*,\s*\{([^}]*)\}\}\}/ or abort "#{name}: #{l}"
    from = ($1 || $2).split(",").map { |x| Integer(x.strip) }
    to = $4.split(",").map { |x| Integer(x.strip) }
    abort "#{name}: #{l}" unless to.size == $3.to_i || $3.to_i > 3
    [from, to]
  end
end
folds = %w[CaseFold_11 CaseUnfold_11 CaseUnfold_12 CaseUnfold_13].map do |n|
  t = table[n]
  num(t.size) + t.map { |from, to| from.map { |c| num(c) }.join + num(to.size) + to.map { |c| num(c) }.join }.join
end.join

offs = offsets.pack("V*")
head = 20
a = head + names_bin.bytesize
b = a + offs.bytesize
c = b + data.bytesize
File.binwrite(out, [head, a, b, c, props.size].pack("V5") + names_bin + offs + data + folds)
puts "#{props.size} properties, #{names.size} names, #{File.size(out)} bytes (ranges #{data.bytesize}, foldings #{folds.bytesize})"
