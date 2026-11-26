module Util
  def self.check(x)
    x.nope
  end
end

class Config
  Util.check(5)
end
