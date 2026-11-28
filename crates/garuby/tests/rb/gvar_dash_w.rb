# $-W reads 0 / 1 / 2 from $VERBOSE; it is read-only and predefined.
p $-W
$VERBOSE = nil
p $-W
$VERBOSE = true
p $-W
p defined?($-W)
$VERBOSE = false
p $-W
begin
  $-W = 1
rescue NameError => e
  p e
end
