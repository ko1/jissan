# END { } has no scope of its own (as prism): it reads and writes the locals around it, blocks in it capture them.
x = 1
END {
  p x
}
END {
  y = 2
  p y
}
END {
  [1].each { |q| p [x, q] }
}
END {
  y = x + 1
  [2].each { p y }
}
END {
  [1].each { |q| z = x + q; p z }
  w = 5
  [2].each { w += 1 }
  p w
}
