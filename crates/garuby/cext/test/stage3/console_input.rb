# io/console that reads: run.sh feeds the terminal INPUT below by script(1); the results go to the file OUT.
#   INPUT: "xy" "word\n" "s3cret\n" "l1\n" "l2\n" "pqr\n" "\e[5;7R" "\e[1;2R" "pw2\n"
def t(label)
  r = begin
    yield.inspect
  rescue Exception => e
    "raised #{e.class}: #{e.message.lines.first&.chomp}"
  end
  L << "#{label}: #{r}"
end
L = []
require "io/console"
require "io/nonblock"
I = $stdin
t(:tty) { [I.tty?, I.ttyname == $stdout.ttyname, I.winsize.size, I.echo?, I.fileno] }
t(:getch) { I.getch }
t(:getch_opts) { I.getch(min: 1, time: 0, intr: true) }
t(:noecho_gets) { I.noecho(&:gets) }
t(:getpass) { I.getpass("Pass: ") }
t(:raw_gets) { I.raw { |io| [io.gets, io.echo?] } }
t(:pending) { [I.wait_readable(5).equal?(I), I.input_pending?, I.gets] }
t(:ahead) { [I.getbyte, I.input_pending?, I.getc, I.gets, I.input_pending?] }
t(:cursor) { IO.console.cursor }
t(:cursor2) { IO.console.cursor }
t(:cursor_no) { I.cursor }
t(:console) { c = IO.console; [c.class, c.fileno > 2, c.tty?, c.sync, c.path, c.equal?(IO.console), c.winsize == I.winsize, File.console.equal?(c)] }
t(:console_send) { [IO.console(:winsize) == I.winsize, IO.console(:echo?), (IO.console(:no_such) rescue $!.class)] }
t(:console_getpass) { IO.console.getpass("P2: ") }
t(:console_close) { c = IO.console; r = IO.console(:close); d = IO.console; [r, c.closed?, d.equal?(c), d.closed?] }
t(:console_reopened) { c = IO.console; c.close; IO.console.closed? }
t(:nonblock) { a = I.nonblock?; I.nonblock { |io| [a, io.nonblock?] } << I.nonblock? }
t(:console_size) { require "io/console/size"; IO.console_size == I.winsize }
t(:getch_time) { I.iflush; a = Process.clock_gettime(Process::CLOCK_MONOTONIC); r = I.getch(min: 0, time: 0.3); [r, (Process.clock_gettime(Process::CLOCK_MONOTONIC) - a).between?(0.2, 5)] }
t(:getch_none) { [I.getch(min: 0, time: 0), I.raw(min: 0, time: 0.1) { |io| [io.getbyte, io.read(3), io.gets] }] }
t(:raw_timeout) { I.timeout = 0.2; begin; I.raw { |io| io.getc }; rescue => e; [e.class, e.message]; ensure I.timeout = nil; end }
t(:at_end) { [I.echo?, I.console_mode.min] }
File.write(ENV["OUT"], L.join("\n") + "\ndone\n")
