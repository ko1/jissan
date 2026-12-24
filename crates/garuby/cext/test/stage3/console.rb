# Without a terminal: what raises, and what only writes.  With one (run.sh gives it by script(1)): `TTY=1`.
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
O = $stdout
E = $stderr
t(:consts) { [IO::Console::VERSION, IO::Console::Mode, IO::Console::Mode.instance_methods(false).sort, IO::Console::Mode::VERSION] }
t(:mode_new) { IO::Console::Mode.new }
t(:mode_alloc) { m = IO::Console::Mode.allocate; [m.echo?, m.min, m.time, m.raw.class, m.dup.min] }
t(:mode_min) { m = IO::Console::Mode.allocate; [(m.min = 300), m.min, (m.min = nil), m.min, (m.min = -4), m.min, (m.time = 1.5), m.time, (m.time = nil), m.time] }
t(:mode_echo) { m = IO::Console::Mode.allocate; m.echo = true; a = m.echo?; m.echo = nil; [a, m.echo?] }
t(:mode_raw) { m = IO::Console::Mode.allocate; r = m.raw(min: 0, time: 2, intr: true); [r.min, r.time, m.min, m.raw!(min: 5).equal?(m), m.min] }
t(:mode_raw_kw) { IO::Console::Mode.allocate.raw(foo: 1) }
t(:mode_raw_intr) { IO::Console::Mode.allocate.raw(intr: 1) }
t(:mode_raw_arg) { IO::Console::Mode.allocate.raw(1) }
t(:arity) { [IO.instance_method(:raw).arity, IO.instance_method(:winsize=).arity] }
require "stringio"   # (it has IO's "generic_readable")
t(:str_getch) { StringIO.new("xy").getch }
t(:str_getpass) { f = StringIO.new("secret\n"); f.getpass }
if ENV["TTY"]
  t(:tty) { [O.isatty, E.tty?] }
  t(:winsize) { O.winsize = [24, 80]; a = O.winsize; E.winsize = [33, 101, 5, 6]; [a, O.winsize] }
  t(:winsize_bad) { O.winsize = [1, 2, 3] }
  t(:winsize_nil) { O.winsize = [nil, 70]; O.winsize }
  t(:winsize_type) { O.winsize = ["a", 1] }
  t(:echo) { a = O.echo?; O.echo = false; b = O.echo?; O.echo = true; [a, b, O.echo?] }
  t(:noecho) { r = O.noecho { |io| [io.equal?(O), io.echo?] }; r << O.echo? }
  t(:mode) { m = O.console_mode; [m.class, m.echo?, m.min, m.time] }
  t(:raw) { m = O.console_mode; r = O.raw { |io| k = io.console_mode; [k.echo?, k.min, k.time] }; r << O.echo? << (O.console_mode.min == m.min) }
  t(:raw_opts) { O.raw(min: 0, time: 1.2, intr: true) { |io| k = io.console_mode; [k.min, k.time] } }
  t(:raw_nested) { O.raw { O.cooked { O.echo? } } }
  t(:raw_raise) { O.raw { raise KeyError, "in raw" } }
  t(:after_raise) { O.echo? }
  t(:raw_break) { O.raw { break 3 } }
  t(:after_break) { O.echo? }
  t(:raw_bang) { m = O.console_mode; r = [O.raw!.equal?(O), O.echo?, O.cooked!.equal?(O), O.echo?]; O.console_mode = m; r }
  t(:set_mode) { m = O.console_mode; n = m.raw(min: 3, time: 4); O.console_mode = n; k = O.console_mode; O.console_mode = m; [k.min, k.time, O.console_mode.min == m.min] }
  t(:set_mode_bad) { O.console_mode = 1 }
  t(:flushes) { [O.iflush.equal?(O), O.oflush.equal?(O), O.ioflush.equal?(O)] }
  t(:ttyname) { a = O.ttyname; [a.class, a.start_with?("/dev/pts/"), a == E.ttyname, a.frozen?, a.encoding] }
  t(:many) { 1000.times { |i| O.winsize; O.noecho { }; O.console_mode.raw } ; O.echo? }
else
  t(:tty) { [O.isatty, E.tty?] }
  t(:winsize) { O.winsize }
  t(:winsize_set) { O.winsize = [1, 2] }
  t(:winsize_bad) { O.winsize = [1, 2, 3] }
  t(:winsize_err) { E.winsize }
  %i[echo? raw! cooked! console_mode iflush ioflush oflush].each { |m| t(m) { O.send(m) } }
  t(:echo) { O.echo = true }
  t(:raw) { O.raw { :never } }
  t(:raw_kw) { O.raw(foo: 1) { } }
  t(:raw_arg) { O.raw(1) { } }
  t(:noecho) { O.noecho { :never } }
  t(:cooked) { O.cooked { :never } }
  t(:mode_set) { O.console_mode = IO::Console::Mode.allocate }
  t(:mode_set_bad) { O.console_mode = 1 }
  t(:ttyname) { O.ttyname }
  t(:cursor) { O.cursor }
  # (no controlling terminal: run.sh starts it by setsid)
  t(:console) { [IO.console, IO.console(:close), IO.console(:fileno), File.console] }
  t(:console_type) { IO.console("close") }
end
# (what these write is in the output of both)
t(:escapes) do
  [O.goto(3, 4), O.goto_column(2), O.erase_line(0), O.erase_screen(2), O.cursor_up(2), O.cursor_down(3), O.cursor_left(1), O.cursor_right(1), O.cursor_right(-4), O.cursor_up(0),
   O.scroll_forward(2), O.scroll_backward(1), O.clear_screen, O.hide_cursor, O.show_cursor, (O.cursor = [1, 2])].map { |x| x.equal?(O) || x }
end
t(:erase_bad) { O.erase_line(3) }
t(:erase_bad2) { O.erase_screen(-1) }
t(:cursor_bad) { O.cursor = [1] }
t(:cursor_bad2) { O.cursor = 1 }
t(:goto_neg) { O.goto(-1, 0) }
t(:beep) { O.flush; O.beep.equal?(O) }
t(:pressed) { O.pressed?(1) }
t(:check_winsize) { O.check_winsize_changed { } }
t(:events) { O.console_input_events }
t(:respond) { %i[pressed? check_winsize_changed console_input_events raw].map { |m| [m, O.respond_to?(m)] } }
O.puts
O.puts L
O.puts "done"
