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
