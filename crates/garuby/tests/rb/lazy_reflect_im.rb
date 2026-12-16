# the first call is a listing: it sees what ext.rb defines
p String.instance_methods(false).include?(:partition)
p Array.public_instance_methods.include?(:bsearch)
p Integer.instance_methods.include?(:digits)
p Kernel.private_instance_methods.include?(:catch)
p Kernel.instance_methods.include?(:catch)
