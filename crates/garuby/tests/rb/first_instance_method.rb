# A method object of a class whose methods are not loaded yet.
p IO.instance_method(:read).name
p Dir.instance_method(:children).name, Time.instance_method(:year).name
