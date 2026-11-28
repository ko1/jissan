def t
  yield
rescue Exception => e
  puts "#{e.class}: #{e.message} cause=#{e.cause.inspect}"
end
t { raise "a" }
begin
  raise "outer"
rescue => o
  t { raise "inner" }
  t { raise TypeError, "tm" }
  t { raise TypeError.new("obj") }
  t { raise "explicit", cause: nil }
  t { raise "explicit2", cause: RuntimeError.new("given") }
  t { raise "bad", cause: 3 }
  t { raise cause: o }
  t { raise TypeError, "k", cause: o }
  t { raise o }
  t { raise }
end
p $!
begin
  begin
    raise "A"
  rescue => a
    raise "B"
  end
rescue => b
  p b.cause.message, b.cause.equal?(a)
  p b.cause.cause
end
e = RuntimeError.new("pre")
begin
  raise e
rescue
end
begin
  raise "X"
rescue
  begin
    raise e
  rescue => z
    p z.cause
  end
end
begin
  begin
    raise "ens1"
  ensure
    begin
      raise "ens2"
    rescue => x
      p x.cause
    end
  end
rescue => y
  p y.cause
end
begin
  begin
    raise "first"
  rescue
    raise "second"
  end
rescue => s
  p s.cause.message
end
p RuntimeError.new("z").cause
begin
  raise RuntimeError, "m", cause: 1
rescue TypeError => e
  p e.message
end
t { raise "m", cause: RuntimeError }
t { raise cause: nil }
