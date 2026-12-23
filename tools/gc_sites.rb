#!/usr/bin/env ruby
# The rooting rule (docs/gc.md "The rule for Rust code") read from the GC points: every call
# of a function that may collect, with the variables bound before it and used after it.
# The other view of tools/gc_audit.rb (which lists variables); the same limits: no types, no
# control flow (a use in another `match` arm or after a `return` counts), names not paths.
#
#   ruby tools/gc_sites.rb [--review] crates/garuby/src/array.rs ...
#
# A line: file:line fn callee | var@line[how it was bound] use LINE; ... | flags
#   ARG-BEFORE{..}  the call is an argument after other arguments (evaluated before it)
#   IN-FOR{..}      in a `for` over something that is not a range of numbers
#   IN-CLOSURE{..}  in a closure of an iterator adapter
# --review: without the variables that are not references by their binding (NOT_REF), and
# without the calls left with no variable and no flag.  stderr: the counts per file.
# GCSET=1 prints the functions taken for GC points, per file.
#
# A GC point: `Vm::collect` and every function with `&mut Vm` (or `&mut self` in `impl Vm`)
# that reaches it, by name (a call resolves to its own file's function first; `vm.f` to
# vm.rs's).  The compiler, the heap and the JIT's compiler are left out (SKIP_FILES).
# `check_frozen`, `recv_mut`, `set_ivar` and the like are GC points only when they fail.
SEEDS = %w[collect].freeze
SKIP_FILES = /\/(compile|code|prism\w*|insn|fdlibm|bigint|main|lib)\.rs\z|\/jit\/(build|lower|kassan)\.rs\z|\/jit\/opt\/|\/heap\//

def strip(src)
  out = src.dup
  i = 0
  n = src.size
  blank = ->(a, b) { (a...b).each { |k| out[k] = " " unless src[k] == "\n" } }
  while i < n
    c = src[i]
    if c == "/" && src[i + 1] == "/"
      j = src.index("\n", i) || n
      blank.(i, j)
      i = j
    elsif c == "/" && src[i + 1] == "*"
      j = (src.index("*/", i + 2) || n - 2) + 2
      blank.(i, j)
      i = j
    elsif c == '"'
      j = i + 1
      j += (src[j] == "\\" ? 2 : 1) while j < n && src[j] != '"'
      blank.(i + 1, j)
      i = j + 1
    elsif c == "'" && (m = src[i, 8].match(/\A'(\\.[^']*|[^'\\])'/))
      blank.(i + 1, i + m[0].size - 1)
      i += m[0].size
    else
      i += 1
    end
  end
  out
end

def match_brace(s, open)
  depth = 0
  i = open
  while i < s.size
    case s[i]
    when "{", "(", "[" then depth += 1
    when "}", ")", "]"
      depth -= 1
      return i if depth == 0
    end
    i += 1
  end
  s.size - 1
end

# Bindings that hold no reference: a ClassId, an index of the roots, a count, a name.
NOT_REF = /\[closure\] |\[let(:\w+)?=(ClassId::\w+\]|\(?(vm|self)\.push_root|vm\.new_class|vm\.new_anon_class|vm\.singleton_class|vm\.lookup|vm\.ec\.roots\.len|\(?intern\(|a\.blk|vm\.define|loc_syms|Mode::|Spec::|Ok\(\(\)\)|vm\.name_arg|vm\.classes\[|fd_of|\(?-?\d[\w.]*(, *(-?\d[\w.]*|false|true|None|mid))*\)?\]|\(?(false|true)(, *(false|true))*\)?\]|\(usize::MAX|n \/ \d|len\(vm|redirected|vm\.real_class|keyword_args|n\.saturating|Value::class\(vm\.warning|find\(vm, ClassId)|\[let:Builtin|\[for=\[\(?(" "|ClassId)|\[param (Src|Where|&mut \[usize\]|&mut Option<Vec<\(usize)|\[let=\|vm: &Vm/

Fn = Struct.new(:file, :name, :sig, :body_from, :body_to, :src, :owner, :pos)
SRC = {}

def functions(file)
  s = (SRC[file] ||= strip(File.read(file)))
  impls = []
  s.scan(/\bimpl\b(?:\s*<[^{]*?>)?\s+([^{;]*?)\{/) do
    m = Regexp.last_match
    open = m.end(0) - 1
    ty = m[1].strip.sub(/.*\bfor\s+/, "")[/\w+/]
    impls << [open, match_brace(s, open), ty]
  end
  fns = []
  s.scan(/\bfn\s+(\w+)\s*(<[^>(]*>)?\s*\(/) do
    m = Regexp.last_match
    paren = m.end(0) - 1
    close = match_brace(s, paren)
    open = s.index(/[{;]/, close)
    next if open.nil? || s[open] == ";"
    owner = impls.select { |a, b, _| a < m.begin(0) && m.begin(0) < b }.max_by { |a, _, _| a }&.last
    fns << Fn.new(file, m[1], s[paren..close], open, match_brace(s, open), s, owner, m.begin(0))
  end
  fns
end

def line_of(s, pos) = s[0, pos].count("\n") + 1

# [name, matchdata, kind]: kind :vm (vm.f / self.f), :free (f( or path::f()
def calls(body, in_vm_impl)
  out = []
  body.scan(/((?:\b\w+\s*\.\s*)|\.\s*)?\b(\w+)\s*(?:::\s*<[^>()]*>\s*)?\(/) do
    m = Regexp.last_match
    if m[1]
      r = m[1][/\w+/]
      next unless r == "vm" || (r == "self" && in_vm_impl)
      out << [m[2], m, :vm]
    else
      out << [m[2], m, :free]
    end
  end
  out
end

def candidate?(f)
  f.sig =~ /&mut\s+(Vm|crate::vm::Vm)\b/ || (f.owner == "Vm" && f.sig =~ /&mut\s+self/)
end

def gc_points(fns)
  gc = SEEDS.to_h { |n| [n, true] }
  loop do
    added = false
    fns.each do |f|
      next if gc[[f.file, f.name]] || !candidate?(f)
      body = f.src[f.body_from..f.body_to]
      if calls(body, f.owner == "Vm").any? { |n, _, k| n != f.name && gc_call?(gc, f.file, n, k) }
        gc[[f.file, f.name]] = true
        gc[f.name] = true
        added = true
      end
    end
    break unless added
  end
  fns.each { |f| gc[[f.file, f.name]] ||= false }
  gc
end

VMFILE = {}
def gc_call?(gc, file, name, kind)
  return false if %w[Some Ok Err Box vec format matches].include?(name)
  if kind == :vm
    l = gc[[VMFILE[:vm], name]]
    return l unless l.nil?
    return gc[name]
  end
  local = gc[[file, name]]
  local.nil? ? gc[name] : local
end

def block_end(s, pos, limit)
  depth = 0
  i = pos
  while i < limit
    case s[i]
    when "{" then depth += 1
    when "}"
      return i if depth == 0
      depth -= 1
    end
    i += 1
  end
  limit
end

NONHEAP_T = /\A&?(mut\s+)?(usize|u8|u16|u32|u64|i8|i32|i64|i128|isize|f64|bool|char|Sym|ClassId|&str|str|String|Args|Vm|crate::vm::Vm|Vec<u8>|\[u8\]|Blk|Ordering|BigInt|Option<(usize|i64|u32|f64|bool|Sym|ClassId|String|&str|Vec<u8>|BigInt|Ordering)>|fn\b.*|Visibility|Missing|HeapKind|Gen|Regex\w*|Prog\w*)\z/
NOT_VALUE_RHS = /\A\s*(-?\d[\w.]*|true|false)\s*\z|\A\s*(intern\(|format!|String::|"|Vec::<u8>|b")|\.(len|as_fixnum|truthy|is_\w+|top|class_of|real_class|float_of|as_symbol|to_string|to_owned|into_bytes|count_arg|is_empty)\([^()]*\)\??\s*\z|\bas (usize|u32|i64|u64|f64|i32|u8|i128|isize)\s*\z|\A\s*a\.(argc|at|top\(\)|kw)[^.]*\z/

def loops(s, from, to)
  out = []
  s[from..to].scan(/\b(for|while|loop)\b[^{;]*\{/) do
    m = Regexp.last_match
    open = from + m.end(0) - 1
    out << [open, match_brace(s, open), from + m.begin(0)]
  end
  s[from..to].scan(/\.(for_each|map|filter|filter_map|flat_map|any|all|retain|sort_by|sort_unstable_by|try_for_each|position|find|fold|take_while|skip_while|map_while|min_by|max_by|dedup_by|binary_search_by|and_then|unwrap_or_else|map_err|or_else|is_some_and)\s*\(/) do
    m = Regexp.last_match
    open = from + m.end(0) - 1
    out << [open, match_brace(s, open), from + m.begin(0)]
  end
  out
end

def bindings(f)
  s = f.src
  vars = []
  f.sig.scan(/\b(?:mut\s+)?(\w+)\s*:\s*([^,()]*(?:\([^)]*\))?[^,()]*)/) do |n, t|
    t = t.strip
    next if t =~ NONHEAP_T || n == "self"
    vars << [n, f.body_from, f.body_to, "param #{t}"]
  end
  body = s[f.body_from..f.body_to]
  body.scan(/\b(let|for)\b/) do
    kw = Regexp.last_match
    kpos = f.body_from + kw.begin(0)
    m = s.match(/\G(?:let|for)\b([^=;{]*?)(?:=(?!=)|\bin\b)([^;{]*)/, kpos)
    next unless m
    pat, rhs = m[1], m[2].sub(/&&\s*let\b.*/m, "")
    ty = pat[/:\s*([^:].*)\z/m, 1]&.strip
    next if ty && ty =~ NONHEAP_T
    next if !ty && rhs =~ NOT_VALUE_RHS
    is_for = kw[1] == "for"
    next if is_for && rhs =~ /\A\s*\(?[\w.()\s+\-*]*\.\.=?[\w.()\s+\-*]*\)?(\.rev\(\)|\.step_by\([^)]*\))?\s*\z/
    st = (s[0, kpos].rindex(/[;{}]/) || 0) + 1
    cond = is_for || s[st...kpos] =~ /\b(if|while)\b/
    stmt_end = s.index(/[;{]/, m.end(0) - 1) || f.body_to
    scope_end = block_end(s, stmt_end + 1, f.body_to)
    if !cond && s[stmt_end] == "{"
      close = match_brace(s, stmt_end)
      scope_end = block_end(s, close + 1, f.body_to)
      stmt_end = close
    end
    from = cond ? m.end(0) : stmt_end
    pat.sub(/:[^:].*/m, "").scan(/(?<![\w:])[a-z_]\w*\b(?!\s*(?:::|\(|\{))/).each do |n|
      next if %w[mut ref _ let if while for].include?(n)
      vars << [n, from, scope_end, "#{is_for ? 'for' : 'let'}#{ty ? ':' + ty : ''}=#{rhs.strip.gsub(/\s+/, ' ')[0, 50]}"]
    end
  end
  # match arms
  body.scan(/=>/) do
    m = Regexp.last_match
    pos = f.body_from + m.begin(0)
    # pattern start: back to the previous `{`, `,` or `}` at paren depth 0
    i = pos - 1
    depth = 0
    while i > f.body_from
      c = s[i]
      if c == ")" || c == "]" then depth += 1
      elsif c == "(" || c == "[" then break if depth == 0; depth -= 1
      elsif depth == 0 && (c == "{" || c == "}" || c == "," || c == ";") then break
      end
      i -= 1
    end
    pat = s[i + 1...pos].sub(/\bif\b.*/m, "")
    j = pos + 2
    j += 1 while s[j] =~ /\s/
    scope_end = if s[j] == "{" then match_brace(s, j) else
      k = j
      d = 0
      while k < f.body_to
        c = s[k]
        if "({[".include?(c) then d += 1
        elsif ")}]".include?(c) then break if d == 0; d -= 1
        elsif c == "," && d == 0 then break
        end
        k += 1
      end
      k
    end
    pat.scan(/(?<![\w:.])[a-z_]\w*\b(?!\s*(?:::|\(|\{|:))/).each do |n|
      next if %w[mut ref _ box].include?(n)
      vars << [n, pos, scope_end, "arm #{pat.strip.gsub(/\s+/, ' ')[0, 40]}"]
    end
  end
  # closure parameters
  body.scan(/(?<=[(,=]|\bmove)\s*\|([^|]*)\|/) do
    m = Regexp.last_match
    pos = f.body_from + m.end(0)
    j = pos
    j += 1 while s[j] =~ /\s/
    scope_end = if s[j] == "{" then match_brace(s, j) else
      k = j
      d = 0
      while k < f.body_to
        c = s[k]
        if "({[".include?(c) then d += 1
        elsif ")}]".include?(c) then break if d == 0; d -= 1
        elsif (c == "," || c == ";") && d == 0 then break
        end
        k += 1
      end
      k
    end
    m[1].split(",").each do |p|
      n, t = p.split(":", 2).map(&:strip)
      next if t && t =~ NONHEAP_T
      n.to_s.scan(/(?<![\w:])[a-z_]\w*\b/).each do |x|
        next if %w[mut ref _].include?(x)
        vars << [x, pos, scope_end, "closure#{t ? ':' + t : ''}"]
      end
    end
  end
  vars
end

def audit(f, gc)
  s = f.src
  sites = []
  calls(s[f.body_from..f.body_to], f.owner == "Vm").each do |name, m, kind|
    next unless gc_call?(gc, f.file, name, kind)
    pos = f.body_from + m.begin(0)
    sites << [pos, f.body_from + m.end(0) - 1, name]
  end
  return [] if sites.empty?
  lps = loops(s, f.body_from, f.body_to)
  vars = bindings(f)
  sites.map do |gp, gparen, callee|
    call_end = match_brace(s, gparen)
    live = []
    vars.each do |n, from, to, how|
      next unless gp > from && gp < to
      use = /(?<![.\w])#{Regexp.escape(n)}\b(?!\s*(:[^:]|=[^=>]))/
      kill = /(?<![.\w])(let\s+(mut\s+)?|let\s*\([^)]*)?#{Regexp.escape(n)}\b\s*(,[^=;]*\))?(:[^=;]*)?=[^=]/
      found = nil
      if (u = s.index(use, call_end)) && u < to
        k = s.index(kill, gp)
        found = "use #{line_of(s, u)}" unless k && k < u && k > call_end - 1
      end
      unless found
        lps.each do |lo, lc, _|
          next unless lo > from && gp > lo && gp < lc
          if (u = s.index(use, lo)) && u < lc
            found = "loop-use #{line_of(s, u)}"
            break
          end
        end
      end
      live << "#{n}@#{line_of(s, from)}[#{how}] #{found}" if found
    end
    flags = []
    # the statement: back to the previous ; { } at any depth
    st = (s[0, gp].rindex(/[;{}]/) || 0) + 1
    pre = s[st...gp]
    # nested in an argument list / vec! with an earlier sibling that is not trivial
    depth = 0
    sib = nil
    i = gp - 1
    while i >= st
      c = s[i]
      if c == ")" || c == "]" then depth += 1
      elsif c == "(" || c == "["
        if depth == 0
          # we are inside this bracket: the text between it and the call
          seg = s[i + 1...gp]
          break if seg =~ /\|[^|()]*\|/
          sib = seg if seg =~ /,/ && seg !~ /\A\s*(vm|&a|a|\d+|ClassId::\w+|&mut \*?vm|top|a\.top\(\)|[A-Z_]+|intern\([^()]*\)|crate::insn::\w+|\s|,|&\[\]|true|false|None|\w+::\w+)*\z/
          break if sib
        else
          depth -= 1
        end
      end
      i -= 1
    end
    flags << "ARG-BEFORE{#{sib.strip.gsub(/\s+/, ' ')[0, 60]}}" if sib
    # receiver or left operand evaluated before: `x.f(vm.gc())` / `a OP vm.gc()` are rare; show pre if it holds a call
    # inside a for over something not a range, or an iterator closure
    lps.each do |lo, lc, lstart|
      next unless gp > lo && gp < lc
      head = s[lstart...lo].strip.gsub(/\s+/, " ")
      if head =~ /\Afor\b/
        next if head =~ /\bin\s+\(?[\w.()\s+\-*&]*\.\.=?[\w.()\s+\-*&]*\)?(\.rev\(\)|\.step_by\([^)]*\))?\s*\z/
        flags << "IN-FOR{#{head[0, 70]}}"
      elsif head =~ /\A\./
        chain_st = (s[0, lstart].rindex(/[;{}]/) || 0) + 1
        flags << "IN-CLOSURE{#{s[chain_st...lo].strip.gsub(/\s+/, ' ')[-70..] || s[chain_st...lo].strip.gsub(/\s+/, ' ')}}"
      end
    end
    [line_of(s, gp), f.name, callee, live, flags]
  end
end

review = ARGV.delete("--review")
src = File.expand_path("../crates/garuby/src", __dir__)
files = ARGV.map { |x| File.expand_path(x) }
abort "usage: gc_sites.rb [--review] FILE.rs..." if files.empty?
all_files = (Dir["#{src}/*.rs"] + Dir["#{src}/*/*.rs"] + files).uniq.reject { |x| x =~ SKIP_FILES }
VMFILE[:vm] = "#{src}/vm.rs"
every = all_files.flat_map { |x| functions(x) }
gc = gc_points(every)
if ENV["GCSET"]
  every.select { |f| gc[[f.file, f.name]] }.group_by { |f| File.basename(f.file) }.each { |k, v| puts "#{k}: #{v.map(&:name).join(' ')}" }
  exit
end
files.each do |file|
  n = left = 0
  functions(file).each do |f|
    audit(f, gc).each do |line, fn, callee, lv, flags|
      n += 1
      lv = lv.reject { |v| v =~ NOT_REF || v =~ /\A_?(vm|a)@/ } if review
      next if review && lv.empty? && flags.empty?
      left += 1 unless lv.empty? && flags.empty?
      puts "#{File.basename(file)}:#{line} #{fn} #{callee} | #{lv.join('; ')} | #{flags.join(' ')}"
    end
  end
  warn "#{File.basename(file)}: #{n} calls of GC points, #{left} with a variable or a flag#{review ? ' after --review' : ''}"
end
