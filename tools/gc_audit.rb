#!/usr/bin/env ruby
# A rough list of the places to read for the rooting rule (docs/gc.md "The rule for Rust code"):
# a variable that may hold a heap reference, a GC point after it, and a use after the GC point.
# Many false hits (it knows no types and no control flow); it is a reading list, not a check.
#
#   ruby tools/gc_audit.rb [--all] crates/garuby/src/array.rs ...
#
# --all: also the `let`s whose right side does not look like a Value.
# A line: file:line fn: `var` (how it was found) -> the GC point (line, callee) -> a use (line).
#
#   ruby tools/gc_audit.rb --check     the files of tools/gc_audit.baseline: exit 1 if a place is
#                                      not in the baseline (a place = file, fn, variable, callee;
#                                      no line numbers, so that edits elsewhere do not move it)
#   ruby tools/gc_audit.rb --update    writes the baseline (after the new places were read)
# The baseline holds the places that were read and are no leak (docs/gc.md "The audit of the
# rule"): --check shows what a change added to the reading list, nothing more.
#
# A GC point: the constructors of the VM (SEEDS) and every function with `&mut Vm` / `&mut self`
# that reaches one, by name (a call resolves to its own file's function first).  Not followed:
# the methods of other receivers, and the functions of STOP that collect only when they fail
# (`check_frozen`).  Only the first GC point and use of a variable are printed.
# GC_AUDIT_POINTS=1 prints the names taken for GC points.

SEEDS = %w[collect new_string new_string_of new_string_from new_array new_array_of new_float_object
           new_range new_env new_proc new_method new_binding new_fiber new_external new_exception
           new_object call_kw invoke_block invoke run].freeze
STOP = %w[new len push pop get insert remove from into default drop fmt clone iter map next eq cmp hash trace forward with_capacity extend array string check_frozen recv_mut check_class_frozen frozen_error].freeze
VALUE_RHS = /\b(recv|recv_mut|arg|root|pop_root|send\w*|yield_\w+|call\w*|new_\w+|array|get_ivar|global|to_vec|elems\w*|hash_get|block_to_proc|errinfo)\s*\(|regs\[|Value::(NIL|TRUE|FALSE|UNDEF)\b|\.clone\(\)|\.copied\(\)|\.collect/
NOT_VALUE_RHS = /\A\s*(-?\d|true\b|false\b|intern\(|format!|String::|Vec::(new|with_capacity)|"|a\.top\(\)|\w+\.top\(\))|\.(len|as_fixnum|truthy|is_\w+|top|class_of|float_of|as_symbol|to_string|to_owned)\(\)?[^.]*\z|\bas (usize|u32|i64|u64|f64|i32)\s*\z/

# Comments and literals become spaces (the same length, the newlines kept).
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

Fn = Struct.new(:file, :name, :sig, :body_from, :body_to, :src)

def functions(file)
  s = strip(File.read(file))
  fns = []
  s.scan(/\bfn\s+(\w+)\s*(<[^>(]*>)?\s*\(/) do
    m = Regexp.last_match
    name = m[1]
    paren = m.end(0) - 1
    close = match_brace(s, paren)
    open = s.index(/[{;]/, close)
    next if open.nil? || s[open] == ";"
    fns << Fn.new(file, name, s[paren..close], open, match_brace(s, open), s)
  end
  fns
end

def line_of(s, pos) = s[0, pos].count("\n") + 1

# The calls that may be GC points: `vm.f(`, `self.f(`, `Self::f(` and free or path calls `f(`
# (a method of another receiver, `h.insert(`, is not followed: the names collide).
def calls(body)
  out = []
  body.scan(/(\b(?:vm|self)\s*\.\s*|\.\s*)?\b(\w+)\s*\(/) do
    m = Regexp.last_match
    next if m[1] && m[1] !~ /vm|self/
    next if STOP.include?(m[2])
    out << [m[2], m]
  end
  out
end

# name => true (any definition may collect), and [file, name] => true / false for the
# definitions in a file: a call resolves to its own file's definition first.
def gc_points(fns)
  gc = SEEDS.to_h { |n| [n, true] }
  loop do
    added = false
    fns.each do |f|
      next if gc[[f.file, f.name]] || f.sig !~ /&mut\s+(self|Vm|crate::vm::Vm)/
      body = f.src[f.body_from..f.body_to]
      if calls(body).any? { |n, _| n != f.name && gc_call?(gc, f.file, n) }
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

def gc_call?(gc, file, name)
  local = gc[[file, name]]
  local.nil? ? gc[name] : local
end

# The end of the block that holds `pos`.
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

def loops(s, from, to)
  out = []
  s[from..to].scan(/\b(for|while|loop)\b[^{;]*\{/) do
    m = Regexp.last_match
    open = from + m.end(0) - 1
    out << [open, match_brace(s, open)]
  end
  # `.for_each(|x| { .. })`, `.map(|x| ..)` closures called repeatedly.
  s[from..to].scan(/\.(for_each|map|filter|any|all|retain|sort_by|try_for_each|position|find)\s*\(/) do
    m = Regexp.last_match
    open = from + m.end(0) - 1
    out << [open, match_brace(s, open)]
  end
  out
end

def audit(f, gc, all)
  s = f.src
  hits = []
  gcs = []
  calls(s[f.body_from..f.body_to]).each do |name, m|
    next unless gc_call?(gc, f.file, name)
    pos = f.body_from + m.begin(0)
    stmt = s[0, pos].rindex(/[;{}]/) || 0
    next if s[stmt + 1...pos] =~ /\A\s*return\b/ && s[pos..] !~ /\A[^;]*\{/
    gcs << [pos, f.body_from + m.end(0) - 1, name]
  end
  return hits if gcs.empty?
  lps = loops(s, f.body_from, f.body_to)
  vars = []
  f.sig.scan(/\b(?:mut\s+)?(\w+)\s*:\s*([^,()]*(?:\([^)]*\))?[^,()]*)/) do |n, t|
    vars << [n, f.body_from, f.body_to, "param #{t.strip}"] if t =~ /\bValue\b/
  end
  s[f.body_from..f.body_to].scan(/\b(?:let|if let|while let|let Some|for)\b([^=;{]*?)(?:=|\bin\b)([^;{]*)/) do
    m = Regexp.last_match
    pat, rhs = m[1], m[2]
    typed = pat =~ /:\s*[^=]*\bValue\b/
    like = typed || rhs =~ VALUE_RHS
    next unless like || (all && rhs !~ NOT_VALUE_RHS)
    stmt_end = s.index(/[;{]/, f.body_from + m.end(0) - 1) || f.body_to
    scope_end = block_end(s, stmt_end + 1, f.body_to)
    pat.sub(/:.*/m, "").scan(/\b[a-z_]\w*\b/).each do |n|
      next if %w[mut ref _ let if while for].include?(n)
      vars << [n, stmt_end, scope_end, like ? "let" : "let?"]
    end
  end
  vars.each do |n, from, to, how|
    use = /(?<![.\w])#{Regexp.escape(n)}\b(?!\s*(:[^:]|=[^=>]))/
    kill = /(?<![.\w])(let\s+(mut\s+)?|let\s*\([^)]*)?#{Regexp.escape(n)}\b\s*(,[^=;]*\))?(:[^=;]*)?=[^=]/
    found = nil
    gcs.each do |gp, gend, callee|
      next unless gp > from && gp < to
      call_end = match_brace(s, gend)
      # A use after the call (not one of its arguments), with no assignment between.
      if (u = s.index(use, call_end)) && u < to
        k = s.index(kill, gp)
        found = [gp, callee, u, ""] unless k && k < u && k > call_end - 1 && k <= u
      end
      # Or both in a loop the variable is outside of.
      unless found
        lps.each do |lo, lc|
          next unless lo > from && gp > lo && gp < lc
          if (u = s.index(use, lo)) && u < lc
            found = [gp, callee, u, " (loop)"]
            break
          end
        end
      end
      break if found
    end
    next unless found
    gp, callee, u, note = found
    hits << "#{f.file}:#{line_of(s, from)} #{f.name}: `#{n}` (#{how}) -> #{line_of(s, gp)} #{callee} -> use #{line_of(s, u)}#{note}"
  end
  hits.uniq
end

all = ARGV.delete("--all")
check = ARGV.delete("--check")
update = ARGV.delete("--update")
src = File.expand_path("../crates/garuby/src", __dir__)
BASELINE = File.expand_path("gc_audit.baseline", __dir__)
# The files with a `Vm` in them (the others hold no reference across a GC point: docs/gc.md).
BASE_FILES = %w[array bignum binding builtins cvar env fiber float hash math method proc random regexp_stub require
                refine sclass_gc stdio strings structs vm jit/enter jit/mod jit/osr jit/rt].map { |n| "#{src}/#{n}.rs" }
files = check || update ? BASE_FILES : ARGV.map { |f| File.expand_path(f) }
abort "usage: gc_audit.rb [--all] FILE.rs... | --check | --update" if files.empty?
# A place without its line numbers, counted: "file fn `var` callee" => how many.
def keys(hits)
  hits.map { |h| h.sub(/:\d+ /, " ").sub(/ \((let\??|param [^)]*)\) -> \d+ (\w+) -> use \d+( \(loop\))?\z/, ' \2') }.tally
end
every = (Dir["#{src}/*.rs"] + Dir["#{src}/*/*.rs"] + files).uniq.flat_map { |x| functions(x) }
gc = gc_points(every)
if ENV["GC_AUDIT_POINTS"]
  puts gc.keys.grep(String).sort.join(" ")
  exit
end
hits = files.flat_map { |file| functions(file).flat_map { |f| audit(f, gc, all || check || update).map { |h| h.sub("#{src}/", "") } } }
if update
  File.write(BASELINE, "# ruby tools/gc_audit.rb --update (the places of --all that were read; see gc_audit.rb)\n" + keys(hits).sort.map { |k, n| "#{n} #{k}\n" }.join)
  warn "#{hits.size} places written"
elsif check
  base = File.readlines(BASELINE, chomp: true).grep_v(/\A#/).to_h { |l| n, k = l.split(" ", 2); [k, n.to_i] }
  now = keys(hits)
  added = hits.select { |h| k = keys([h]).keys[0]; now[k] > base.fetch(k, 0) }
  puts added
  gone = base.count { |k, n| now.fetch(k, 0) < n }
  warn "#{hits.size} places, #{added.size} not in the baseline#{gone > 0 ? ", #{gone} of the baseline gone (--update)" : ""}"
  exit 1 unless added.empty?
else
  puts hits
  warn "#{hits.size} places"
end
