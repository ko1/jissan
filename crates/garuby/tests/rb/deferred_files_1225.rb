# Files read with methods that are not called: what is wrong in a body is told when the file is read
# (docs/lazy-compile.md 4), in the order written; and the program goes on with its own literals.
require "tmpdir"
$out = []
def Warning.warn(m, **) = $out << m
def told
  $out.clear
  yield
  $out.map { |l| l[/:\d+: warning: .*/].sub("character class has duplicated range", "dup") }
end
Dir.mktmpdir do |d|
  file = lambda do |name, src|
    File.write("#{d}/#{name}.rb", src)
    "#{d}/#{name}.rb"
  end
  # An error only the compiler finds, after literals: nothing of the file runs, and the next file's literals are its own.
  bad = file.("bad", <<~'R')
    a = "one of bad"; $bad_ran = true
    def f = ["two of bad", /[z-a]/]
  R
  begin
    require bad
  rescue SyntaxError => e
    p e.class, e.message[/empty range in char class: .*/], $bad_ran
  end
  require file.("good", %q(p "first of good", "second of good"; def good = "third of good"))
  p good
  p eval('["of an eval", "two of bad"]')

  # The warnings of the literals in bodies, once each, when the file is read.
  w = file.("warns", <<~'R')
    def wa = /[aa]/
    WX = /[bb]/
    def wb(d = /[cc]/)
      def wc = /[dd]/
      [d, %r{[ee]}].each { |x| x.source + /[ff]/.source }
    end
    # a / in a comment, and a "%r"
    def wd = "a/b" + "%r"
    class WK; def m = /[gg]#{1}/; R = /[hh]/; end
  R
  $VERBOSE = true
  p told { load w }
  p told { wb; wc; WK.new.m }
  $VERBOSE = false
  p told { load w }
  $VERBOSE = nil

  # `retry`, `__FILE__`, `__LINE__`, `__dir__`, `DATA`-like ends, magic comments, a body in another encoding.
  load file.("places", <<~'R')
    # frozen_string_literal: true
    def at = [__FILE__[/\w+\.rb/], __LINE__, __dir__ == File.dirname(__FILE__), "lit".frozen?, "a#{1}".frozen?]
    def tries(n = 0)
      n += 1
      raise "again" if n < 3
      n
    rescue RuntimeError
      retry
    end
    p tries, at, at.first.equal?(at.first)
    __END__
    def never = (
  R
  load file.("bin", "# encoding: ascii-8bit\ndef bin = \"\\xff\u00e9\"\n".b)
  p bin.encoding, bin.bytes
  load file.("euc", "# encoding: euc-jp\ndef euc = \"\xa4\xa2\"\n".b)
  p euc.encoding, euc.bytes
end

# What CRuby refuses when it reads a body.
["def z; begin; 1; rescue; [1].each { retry }; end; end", "def z = (begin; 1; rescue; class << self; retry; end; end)", "def y = (class << self; yield; end)", "def y; Class.new { yield }; end", "def x = (while true; class << self; break; end; end)", "def x = proc { redo }", "def x; redo; end", "def x = [1].each { |a| def w = retry }"].each do |src|
  begin
    eval src
    puts "read: #{src}"
  rescue SyntaxError
    puts "refused: #{src}"
  end
end

# Refinements: the scope of a method is where it is written, compiled then or later.
module Dbl
  refine Integer do
    def dbl = self * 2
    def +(o) = "plus #{o}"
    def unused(a = (def in_unused = dbl)) = a
  end
end
class Before; def f = (1.dbl rescue :no); end
using Dbl
class After
  def f = [1.dbl, 1 + 1]
  def g = [3].map(&:dbl)
  def h(x = 4.dbl) = [x].each { |y| return y.dbl }
end
p Before.new.f, After.new.f, After.new.g, After.new.h, 1.unused, 5.in_unused

# `using` written in each way that calls it: the methods after it see the refinement; the word elsewhere is only a word.
["using M%d", "using(M%d)", "self.using M%d", "using  \\\n M%d", "send(:using, M%d)", "send('using', M%d)", "  using(\n M%d)", "using \\\n(M%d)", "x = 1; using M%d if x"].each_with_index do |call, i|
  m = "M#{i}"
  src = "module #{m}; refine(Array) { def marked = #{i} }; end\n#{call % i}\nclass UsingAfter#{i}; def f = [].marked; def g(using: 5) = [using, using + 1]; end\n"
  Dir.mktmpdir do |d|
    File.write("#{d}/u.rb", src)
    load "#{d}/u.rb"
  end
  c = Object.const_get("UsingAfter#{i}").new
  p [i, (c.f rescue $!.class), c.g]
end
# .. and where only the parser sees the call.
{"interpolation" => "x = <<A\n# \#{using ParserSees}\nA\n", "form feed" => "using\fParserSees\n", "label" => "h = {using: 1}\nsend(h.keys[0], ParserSees)\n"}.each do |k, call|
  Dir.mktmpdir do |d|
    File.write("#{d}/m.rb", "module ParserSees; refine(Integer) { def rf = :rf }; end\n")
    File.write("#{d}/u.rb", "#{call}def parser_sees = 1.rf\n")
    load "#{d}/m.rb" unless defined?(ParserSees)
    load "#{d}/u.rb"
  end
  p [k, (parser_sees rescue $!.class)]
end
class OnlyAWord
  # using this word in a comment
  def f(using: 1, **o) = [using, o[:not_using], { using: using }]
  def g
    using = 3
    using += 1
    [using, (using == 4), using.to_s, "#{using}"]
  end
end
p OnlyAWord.new.f(using: 2), OnlyAWord.new.g

# Files of refinements alone (the one that activates them is another): their methods see each other.
Dir.mktmpdir do |d|
  File.write("#{d}/twice.rb", <<~'R')
    module Twice
      refine String do
        def twice = self * 2
        def quad(x = twice) = x.twice
        def later = [self].map { |s| s.quad }
      end
    end
    module Plain
      def by_name = [thrice, [self].map(&:thrice)]
      def thrice = self * 3
    end
    module Imports
      refine(String) { import_methods Plain }
    end
  R
  load "#{d}/twice.rb"
end
using Twice
using Imports
p "a".quad, "b".later, "c".by_name
eval "def in_an_eval = ['d'.twice, 'e'.quad, 1.dbl]", binding
p in_an_eval

module Tools
  def shout = "#{self}!" + inner { |x| x.to_s * 2 }
  def inner = yield(self)
  def never(a = (def deep_in_tools = :deep)) = a
  def two = shout2
  def shout2 = [self, 1].map { |x| x.to_s }
end
class Pre; include Tools; def to_s = "pre"; end
p Pre.new.shout
module ByImport
  refine(String) { import_methods Tools }
  refine(Symbol) { import_methods Tools }
end
using ByImport
p "a".shout, "a".two, :b.shout2, "a".never, Pre.new.two
