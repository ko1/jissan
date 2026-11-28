p $@
begin; raise "x"; rescue; p $@.class, $@ == $!.backtrace; end
p $@
begin
  raise "y"
rescue
  $@ = ["a:1", "b:2"]
  p $!.backtrace, $@
  begin; $@ = 3; rescue => e; p e.class, e.message; end
  begin; $@ = "str"; rescue => e; p e.class, e.message; end
  p $!.backtrace
end
begin
  $@ = ["x"]
rescue => e
  p e.class, e.message
end
begin
  $@ = nil
rescue => e
  p e.class, e.message
end
begin; raise "z"; rescue; begin; $@ = nil; rescue => e; p e.class, e.message; end; end
e = RuntimeError.new("q")
p e.backtrace
p e.set_backtrace("s"), e.backtrace
p e.set_backtrace(["a", "b"]), e.backtrace
p e.set_backtrace(nil), e.backtrace
begin; e.set_backtrace([1]); rescue => x; p x.class, x.message; end
alias $err_pos $@
begin; raise "w"; rescue; p $err_pos == $!.backtrace; end
p $err_pos
