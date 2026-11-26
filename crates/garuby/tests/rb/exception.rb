# rescue by class, variables at the raise
x = 1
begin
  x = 2
  y = 10 / 0
  x = 3
rescue ZeroDivisionError => e
  p x
  p e
  p e.class
end

# the value of begin / rescue / else
v = begin
  1
rescue
  2
else
  3
end
p v
v = begin
  nil + 1
rescue NoMethodError
  2
end
p v

# several classes, several clauses, StandardError by default
def try(n)
  begin
    if n == 0
      1 / 0
    elsif n == 1
      foo
    elsif n == 2
      raise ArgumentError
    elsif n == 3
      raise Exception
    end
    100
  rescue ZeroDivisionError, ArgumentError => e
    p e.class
    200
  rescue => e
    p e.class
    300
  end
end
p try(0)
p try(1)
p try(2)
p try(4)
begin
  try(3)
rescue Exception => e
  p e
end

# through method calls
def deep(n)
  if n == 0
    raise TypeError
  end
  deep(n - 1) + 1
end
begin
  deep(50)
rescue TypeError => e
  p e
end

# ensure: normal, exception, return, break, next
def ens(n)
  begin
    return 10 if n == 0
    1 / 0 if n == 1
    20
  ensure
    p 99
  end
end
p ens(0)
p ens(2)
begin
  ens(1)
rescue => e
  p e
end

i = 0
while i < 5
  i += 1
  begin
    next if i == 2
    break if i == 4
    p i
  ensure
    p 1000 + i
  end
end

# rescue + ensure, nested, re-raise
def nested
  begin
    begin
      raise RuntimeError
    rescue ArgumentError
      p 1
    ensure
      p 2
    end
  rescue RuntimeError => e
    p 3
    raise e
  ensure
    p 4
  end
end
begin
  nested
rescue => e
  p e
end

# retry
n = 0
begin
  n += 1
  raise ArgumentError if n < 3
  p n
rescue ArgumentError
  retry
end

# rescue modifier, def with rescue
p((1 / 0 rescue 5))
def m
  1 / 0
rescue ZeroDivisionError
  7
ensure
  p 8
end
p m

# exception values
e = ArgumentError.new
p e
p e.is_a?(StandardError)
p StandardError === e
p ZeroDivisionError === e
p ZeroDivisionError.superclass
p NoMethodError.superclass.superclass
begin
  raise e
rescue => f
  p f == e
end
begin
  raise
rescue => e
  p e
end
begin
  Foo
rescue NameError => e
  p e.class
end
begin
  raise 1
rescue TypeError => e
  p e
end
