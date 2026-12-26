# After the other Threads ended: main waits, goes on by itself, and is in one long builtin.  Nobody is kept from running
# (the watchdog of a checking build, docs/threads.md 10, took main itself for one that waits its turn).
stop = false
t = Thread.new { nil until stop }
sleep 0.01
stop = true
t.join
long = "abcdefgh" * 8_000_000
2.times { sleep 0.001; p long.tr("a-y", "b-z").size }
r, w = IO.pipe
pid = spawn("sleep 0.05; echo x", out: w)
w.close
p r.read, long.tr("a-y", "b-z").count("c-d")
Process.wait(pid)
