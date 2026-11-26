def each_pair
  3.times do |i|
    2.times do |j|
      yield i, j
    end
  end
end

each_pair do |i, j|
  raise ArgumentError if i == 2
end
