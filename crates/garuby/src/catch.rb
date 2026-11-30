# Kernel#catch / #throw, loaded at the first call (the stubs are in structs.rs).  throw is an Exception raised through the frames.
class UncaughtThrowError < ArgumentError
  attr_reader :tag, :value
  def initialize(tag, value)
    @tag = tag
    @value = value
    super("uncaught throw #{tag.inspect}")
  end
  class Signal < Exception
    attr_reader :tag, :value
    def initialize(tag, value)
      @tag = tag
      @value = value
    end
  end
  TAGS = []
end

module Kernel
  def catch(tag = Object.new)
    UncaughtThrowError::TAGS.push(tag)
    begin
      yield tag
    rescue UncaughtThrowError::Signal => s
      raise unless s.tag.equal?(tag)
      s.value
    ensure
      UncaughtThrowError::TAGS.pop
    end
  end

  def throw(tag, value = nil)
    raise UncaughtThrowError.new(tag, value) unless UncaughtThrowError::TAGS.any? { |t| t.equal?(tag) }
    raise UncaughtThrowError::Signal.new(tag, value)
  end

  private :catch, :throw
end
