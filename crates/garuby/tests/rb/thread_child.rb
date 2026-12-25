# A child process gets nothing of what stops a Thread that computes: no timer, and SIGVTALRM neither blocked, ignored nor caught.
stop = false
Thread.new { i = 0; i += 1 until stop }
show = "grep -E '^Sig(Blk|Ign|Cgt)' /proc/self/status; cat /proc/self/timers"
look = ->(s) { s.lines.map { |l| l =~ /^Sig(...):\s*(\h+)/ ? [$1, $2.hex >> 25 & 1] : l } }
{ "spawn" => -> { r, w = IO.pipe; Process.wait(spawn(show, out: w)); w.close; r.read },
  "backquotes" => -> { `#{show}` },
  "popen" => -> { IO.popen(show, &:read) },
  "system" => -> { r, w = IO.pipe; system(show, out: w); w.close; r.read },
}.each { |name, f| p [name, 10.times.map { look[f.call] }.uniq] }
stop = true
begin
  trap("VTALRM") { }
rescue ArgumentError => e
  p e.message
end
