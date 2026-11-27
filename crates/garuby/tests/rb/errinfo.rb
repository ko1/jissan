# $!: the exception of the innermost rescue clause running (also in the methods it calls).
def show(tag) = puts("#{tag}: #{$!.inspect}")
show :top
begin
  raise "a"
rescue
  show :in_rescue
  begin
    raise ArgumentError, "b"
  rescue
    show :nested
  end
  show :after_nested
end
show :after
p((raise "m" rescue $!))
show :after_modifier
def f = $!
begin
  raise "c"
rescue
  p f
end
begin
  begin
    raise "d"
  ensure
    show :ensure
  end
rescue
  show :outer
end
begin
ensure
  show :ensure_no_exception
end
begin
  raise "e"
rescue => e
  p $!.equal?(e)
end
def g
  yield
rescue
  show :g
end
g { raise "h" }
show :after_g
[1, 2].each do |i|
  begin
    raise "i#{i}"
  rescue
    show :block
    next
  end
end
show :after_next
p [1].each { begin; raise "brk"; rescue; break $!; end }
show :after_block_break
r = begin
  raise "j"
rescue
  begin
    raise "k"
  rescue
    show :k
  end
  $!
end
p r
while true
  begin
    raise "l"
  rescue
    break
  end
end
show :after_break
def h
  raise "n"
rescue
  return $!
end
p h
show :after_return
def h2
  [1].each { begin; raise "n2"; rescue; return $!; end }
end
p h2
show :after_return_from_block
n = 0
begin
  n += 1
  raise "retry#{n}" if n < 3
  show :after_retries
rescue
  show :retry
  retry
end
show :after_retry
begin
  raise "o"
rescue
  begin
    raise
  rescue => e2
    p e2
  end
end
begin
  raise
rescue => e3
  p e3
end
begin
  raise "p"
rescue
  x = (raise "q" rescue $!)
  p x
  show :after_inner_modifier
end
begin
  begin
    raise "r"
  ensure
    begin; raise "s"; rescue; end
    show :ensure2
  end
rescue
end
begin
  begin
    raise "t"
  rescue
    raise "u"
  end
rescue
  show :raised_in_rescue
end
show :end
