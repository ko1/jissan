# The backtrace is the frames where the exception was raised, not those it later leaves:
# kept in a variable, raised again from another method, it still shows its first frames.
def make
  [1].each do
    begin
      raise ArgumentError, "made in a block"
    rescue => e
      return e
    end
  end
end

def other(e) = deeper(e)
def deeper(e) = raise(e)

saved = make
other(saved)
