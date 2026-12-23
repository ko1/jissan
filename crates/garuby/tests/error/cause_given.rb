begin
  raise ""
rescue => e
  raise "z", cause: StandardError.new("never raised")
end
