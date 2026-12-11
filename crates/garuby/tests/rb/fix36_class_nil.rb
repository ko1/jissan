begin
  class L < nil; end
rescue TypeError => e
  p e.message
end
begin
  Class.new(nil)
rescue TypeError => e
  p e.message
end
begin
  Class.new(3)
rescue TypeError => e
  p e.message
end
class M; end
p M.superclass
