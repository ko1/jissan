p Array.instance_method(:bsearch).owner
p Integer.instance_method(:digits).name
begin
  Integer.instance_method(:no_such)
rescue NameError => e
  puts e.message
end
