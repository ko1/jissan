# require / require_relative (docs/require.md 3).  The files it reads are in require/; no
# output shows a path that depends on where the tests are.
x = 1
p require_relative("require/a")
p require_relative("require/a")
p require_relative("require/a.rb")
p require(__dir__ + "/require/a")
p defined?(a_local)
p x
p A_CONST
p a_def
begin
  Object.new.a_def
rescue NoMethodError => e
  p e.message
end
p $LOADED_FEATURES.equal?($")
p $LOAD_PATH.equal?($:)
p $".select { |f| f.end_with?("/require/a.rb") }.size

# require_relative is relative to the file of the code that calls it.
require_relative "require/inner/b"
p load_c
p load_c

# The rest of a file after a top-level `return` is not run.
p require_relative("require/ret")

# A circular require: the inner one is false.
p require_relative("require/c1")

# In a class body: the file's top level is still main's, at the top level.
module M
  class R
    DB = {}
    require_relative "require/mapper"
  end
end
p M::R::DB
p defined?(InClass)

# An exception in the file: the feature is not added, a second require reads it again.
2.times do
  begin
    require_relative "require/raises"
  rescue RuntimeError => e
    p e.message
  end
end
p $".select { |f| f.end_with?("/require/raises.rb") }.size

# Errors.
begin
  require 1
rescue TypeError => e
  p e.message
end
begin
  require "garuby_no_such_feature"
rescue LoadError => e
  p e.message
  p e.class.superclass
end
begin
  require "garuby_no_such_feature.so"
rescue LoadError => e
  p e.message
end
begin
  require_relative "require/no_such_file"
rescue LoadError => e
  p e.message.start_with?("cannot load such file -- /")
  p e.message.end_with?("/require/no_such_file")
end
begin
  begin
    require_relative "require/syntax_error"
  rescue => e
    p :not_here
  end
rescue SyntaxError => e
  p e.class.superclass
  p e.message.include?("require/syntax_error.rb:2: syntax errors found\n")
end
p $".select { |f| f.end_with?("/require/syntax_error.rb") }.size

# Already loaded at boot (CRuby's $LOADED_FEATURES without a directory).
p require("set")
p require("set.rb")
p require("enumerator")

# load: every time, not a feature, no .rb added; $LOAD_PATH first.
p load(__dir__ + "/require/loaded.rb")
p load(__dir__ + "/require/loaded.rb")
p defined?(loaded_local)
p $".select { |f| f.end_with?("/require/loaded.rb") }.size
$LOAD_PATH.unshift(__dir__ + "/require")
p load("loaded.rb")
p require("ret")
begin
  load("loaded")
rescue LoadError => e
  p e.message
end
