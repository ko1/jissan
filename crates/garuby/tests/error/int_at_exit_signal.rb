at_exit { raise "y" }
raise SignalException, "TERM"
