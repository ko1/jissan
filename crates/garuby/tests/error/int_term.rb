at_exit { $stderr.puts "at_exit" }
trap("EXIT") { $stderr.puts "trap EXIT" }
Process.kill(:TERM, $$)
