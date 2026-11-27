def m(list)
  for x in list
    raise ArgumentError, "bad #{x}" if x > 1
  end
end
m([1, 2])
