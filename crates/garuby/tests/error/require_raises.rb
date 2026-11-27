# The backtrace through a required file: its top level is '<top (required)>', the require is
# a frame of its own.  (The directory of the tests is left out of the .expected.)
def go
  require_relative "require/raises"
end
go
