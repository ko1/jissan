at_exit { $stderr.puts "last" }
at_exit { raise "y" }
at_exit { throw :q }
raise "x"
