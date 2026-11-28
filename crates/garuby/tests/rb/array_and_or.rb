p [1, 1, 2, 3, 3] & [3, 1, 4]
p [1, 2] & []
p [1, 2, 2] | [2, 3, 3]
p ["a", "b", "a"] & ["a"]
p ["a"] | ["a", "b"]
p [1, 1.0] & [1.0]
p [[1], [1]] | [[1], [2]]
begin
  [1] & 3
rescue TypeError => e
  p e.message
end
begin
  [1] | nil
rescue TypeError => e
  p e.message
end
