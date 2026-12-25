# an exception sent while a finalizer runs comes after it
def deep(n) = n == 0 ? 0 : deep(n - 1) + 1
log = []
t = Thread.new do
  Thread.current.report_on_exception = false
  begin
    3.times { ObjectSpace.define_finalizer(Object.new, proc { log << :in; sleep 0.05; log << :out }) }
    deep(200)
    GC.start
    sleep 1
    log << :no
  rescue => e
    log << e.message
  end
end
Thread.pass until log.include?(:in)
t.raise "sent"
t.join
before = log.take_while { |x| x != "sent" }   # (a finalizer left over may run after it)
p log.first(2), log.include?("sent"), before.count(:in) == before.count(:out), log.include?(:no)
