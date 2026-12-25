# What ruby/spec found: syswrite of a pipe, IO.copy_stream between processes, an internal encoding UTF-16, Mutex#sleep.
#   IO.copy_stream(STDIN, STDOUT) in a child that gets "bar"   actual (garuby ecdaa40): nothing until its input ends   expected: "bar"
#   IO.readlines(f, internal_encoding: "UTF-16") of "è"        actual: InvalidByteSequenceError   expected: the text
#   Mutex.new.sleep                                            actual: sleeps for ever   expected: ThreadError
require "rbconfig"
require "tmpdir"
require "io/nonblock"
$stdout.sync = true
$VERBOSE = nil
def t; r = yield; p r; rescue => e; puts "#{e.class}: #{e.message}"; end

# syswrite is one write(2): what a pipe has room for
r, w = IO.pipe
n = w.syswrite("a" * 2_000_000)
p n > 0, n < 2_000_000
t { w.write_nonblock("a", exception: false) }
p r.readpartial(3_000_000).size == n
t { w.syswrite("ab") }
r.close
t { w.syswrite("a") }
Dir.mktmpdir do |dir|
  File.open("#{dir}/f", "w+") { |f| t { f.syswrite("x" * 300_000) }; t { f.size } }

  # text in UTF-16 and UTF-32: one byte order mark, and characters are not cut
  f = "#{dir}/lines"
  File.write(f, "Voici la ligne une.\nQui è la linea due.\n\n\nAquí estáあ\n")
  %w[UTF-16 UTF-32].each { |e| p IO.readlines(f, external_encoding: "UTF-8", internal_encoding: e).map(&:b) }
end

# a copy gives what has come at once, not when its input ends
r, w = IO.pipe
r2, w2 = IO.pipe
pid = spawn(RbConfig.ruby, "-e", "IO.copy_stream(STDIN, STDOUT)", in: r, out: w2, w => :close, r2 => :close)
w.write "bar"
p IO.select([r2], nil, nil, 30)&.size, r2.read(3)
w.close
Process.wait(pid)
p $?.exitstatus

# Mutex#sleep: of an owner, who has it again after it
m = Mutex.new
t { m.sleep(-1) }
t { m.sleep("x") }
t { m.sleep(0.001) }
t { m.sleep }
m.lock
t { m.sleep(-1) }
t { m.sleep(0.01) }
t { m.sleep("x") }
t { m.locked? && m.owned? }
