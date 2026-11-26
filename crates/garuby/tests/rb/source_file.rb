# __FILE__ is the path the script was given as; __LINE__ the line it is on
p __FILE__.end_with?("source_file.rb")
p __FILE__ == __FILE__
p __FILE__.class
s = __FILE__
s << "x"
p s.end_with?("rbx"), __FILE__.end_with?("rb")
puts "main" if __FILE__ == $0
p __LINE__
def line_in_method
  __LINE__
end
p line_in_method
p [1].map { __LINE__ }
p(
  __LINE__
)
