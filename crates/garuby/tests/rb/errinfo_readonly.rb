# $! is read-only: assigning it is a NameError (after the value is evaluated).
def try
  yield
rescue NameError => e
  puts "#{e.class}: #{e.message}"
end

try { $! = 1 }
try { $! = (puts "evaluated"; 2) }
try { a, $! = 1, 2 }
try { $! ||= 3 }
p $!
begin
  raise "x"
rescue
  try { $! = 4 }
  p $!.message
  try { $! &&= 5 }
  try { $! += 6 }
  p $!.message
end
p $!
p defined?($! = 1)
$x = 7
p $x
