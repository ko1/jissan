# One file of ruby/spec through mspec's runtime: GARUBY mspec_launch.rb FILE  (MSPEC_LIB, SPEC_TEMP_DIR:
# tools/upstream/run.rb sets them).  mspec's own scripts are left out: their option parser and config
# files need more than the specs do.  What mspec itself calls and garuby lacks is defined here, so a spec
# of these methods says nothing: File.realpath / realdirpath / executable?, Dir.delete, Kernel.load.
class File
  def self.realpath(p, d = nil) = File.expand_path(p, *[d].compact) unless respond_to?(:realpath)
  def self.realdirpath(p, d = nil) = File.expand_path(p, *[d].compact) unless respond_to?(:realdirpath)
  def self.executable?(p) = File.exist?(p) unless respond_to?(:executable?)
end
class Dir
  def self.delete(d) = `rmdir '#{d}'` unless respond_to?(:delete)
end
$mspec_main = self
module Kernel
  def self.load(f, w = false) = $mspec_main.send(:load, f) unless respond_to?(:load)
end
ENV['MSPEC_RUNNER'] = '1'
$LOAD_PATH.unshift(ENV['MSPEC_LIB'])
require 'mspec'

class Tally
  def initialize = (@examples = @failures = @errors = 0)
  def register = %i[exception before finish].each { |a| MSpec.register a, self }
  def before(_) = @examples += 1

  def exception(x)
    x.failure? ? @failures += 1 : @errors += 1
    puts "#{x.failure? ? 'FAILED' : 'ERROR'} #{x.description}: #{x.message.to_s.lines.first(2).join.chomp}"
  end
  def finish = puts("TALLY #{@examples} #{@failures} #{@errors}")
end
Tally.new.register
MSpec.register_files [File.expand_path(ARGV.shift)]
MSpec.process
