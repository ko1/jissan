# What `handle_interrupt` holds back until a wait; `raise` in the methods of Thread is not Thread#raise.
t = Thread.start {}
begin; t.name = "foo\0bar"; rescue ArgumentError => e; p e.class; end
begin; t.name = "foo".encode(Encoding::UTF_32BE); rescue ArgumentError => e; p e.message; end
t.kill
begin; p t.join.equal?(t); rescue => e; p [:join, e]; end
def x
  t = Thread.start {}
  begin; t.name = []; rescue TypeError => e; p e.class; end
  t.kill
  t.join
  p :fine
ensure
  t.kill
  t.join
  p :ens
end
x
      th_waiting = false
      t = Thread.new {
        Thread.current.report_on_exception = false
        Thread.handle_interrupt(RuntimeError => :on_blocking) {
          th_waiting = true
          nil while th_waiting
          p :ok
          p :ok
        }
      }
      Thread.pass until th_waiting
      t.raise RuntimeError
      th_waiting = false
      t.join rescue p $!
def y
    r = nil
    q = Thread::Queue.new
    e = Class.new(Exception)
    th_s = Thread.current
    th = Thread.start {
      begin
        Thread.handle_interrupt(Object => :on_blocking){
          begin
            q.pop
            Thread.current.raise RuntimeError, "will raise in sleep"
            r = :ok
            sleep
          ensure
            th_s.raise e, "raise from ensure", $@
          end
        }
      rescue RuntimeError => x
        p x
      end
    }
    begin; q << true; th.join; rescue e => x; p x.message; end
    p r
end
y
