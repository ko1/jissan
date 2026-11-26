# operators with their own instruction
p 7 / 2
p -7 / 2
p 7 % 3
p -7 % 3
p 7 % -3
p 1 != 2
p 1 != 1
p nil != nil
p !1
p !nil
p (not true)
begin
  1 / 0
rescue ZeroDivisionError => e
  p e
end
begin
  1 % 0
rescue ZeroDivisionError => e
  p e
end

# global variables and constants
p $x
$x = 10
def g
  $x = $x + 1
end
g
p $x
Limit = 100
def lim
  Limit
end
p lim

# classes: exception subclasses with methods
class AppError < StandardError
  def code
    42
  end
end
class NotFound < AppError
  def code
    404
  end
  def twice
    code * 2
  end
end
p NotFound.superclass
p NotFound.superclass.superclass
begin
  raise NotFound
rescue AppError => e
  p e
  p e.class
  p e.code
  p e.twice
  p e.is_a?(StandardError)
end
begin
  raise AppError
rescue NotFound
  p 1
rescue AppError => e
  p e.code
end
v = class Empty
end
p v
v = class WithValue
  7
end
p v

# reopening, and methods of built-in classes
class AppError
  def more
    code + 1
  end
end
begin
  raise NotFound
rescue => e
  p e.more
end
class Integer
  def double
    self * 2
  end
end
p 21.double
class NilClass
  def double
    0
  end
end
p nil.double
class Object
  def hello
    1000
  end
end
p 5.hello
p hello

# errors
begin
  class AppError < RuntimeError
  end
rescue TypeError => e
  p e
end
begin
  class Bad < 1
  end
rescue TypeError => e
  p e
end
begin
  Limit.foo
rescue NoMethodError => e
  p e
end
begin
  NotFound.foo
rescue NoMethodError => e
  p e
end

# redefining an Integer operator turns the fast paths off
def add(a, b)
  a + b
end
p add(1, 2)
class Integer
  def +(o)
    99
  end
end
p add(1, 2)
p 1 + 2
p 5 - 2
