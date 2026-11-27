# Read by ../require.rb.
p self
p defined?(x)
a_local = 2
p a_local
A_CONST = 3
def a_def = :a_def
p File.basename(__FILE__)
p File.basename(__dir__)
[1, 2].each { |i| p i }
