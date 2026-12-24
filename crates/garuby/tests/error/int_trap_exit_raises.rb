trap(:EXIT) { raise "t" }
at_exit { $stderr.puts 1 }
raise "x"
