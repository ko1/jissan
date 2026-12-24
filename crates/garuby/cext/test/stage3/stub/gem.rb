# (singleton.rb undefines it; garuby has it from bundle 1B on)
class Module
  private def extend_object(o) = nil
end unless Module.private_method_defined?(:extend_object)

# (the atomic groups of nokogiri/css/tokenizer.rb: there is nothing in them to go back to; until bundle 3)
begin
  Regexp.new("(?>a)")
rescue NotImplementedError
  class << Regexp
    alias __new new
    def new(s, *r) = __new(s.is_a?(String) ? s.gsub("(?>", "(?:") : s, *r)
  end
end

# What nokogiri/version/info.rb wants of rubygems, for an engine that has none (docs/rails-plan.md, bundle 7).
module Gem
  class Version
    include Comparable
    attr_reader :segments
    def initialize(s) = (@s = s.to_s; @segments = @s.split(".").map(&:to_i))
    def <=>(other) = segments <=> other.segments
    def to_s = @s
  end

  # "~> 2.6" and "x.y": no more than Nokogiri asks for
  class Requirement
    def initialize(r) = (@op, @v = r[/\A[^\d ]+/] || "=", Version.new(r[/\d.*/]))
    def satisfied_by?(v)
      case @op
      when "=" then v.segments == @v.segments
      when ">=" then (v <=> @v) >= 0
      when "<" then (v <=> @v) < 0
      when "~>" then (v <=> @v) >= 0 && v.segments[0, @v.segments.size - 1] == @v.segments[0..-2]
      else raise ArgumentError, @op
      end
    end
  end

  class Platform
    def self.local = "x86_64-linux"
  end
end unless defined?(Gem)
