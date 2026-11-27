class Ghost
  def method_missing(name, *args)
    return :handled if name == :known
    super
  end
end

g = Ghost.new
p g.known
g.unknown(1, 2)
