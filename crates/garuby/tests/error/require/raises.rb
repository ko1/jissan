def rr
  [1].each { raise ArgumentError, "in a block of a required file" }
end

rr
