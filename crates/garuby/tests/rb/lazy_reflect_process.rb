p Process.respond_to?(:exit!)
p Process.respond_to?(:abort)
p Thread::Mutex.new.respond_to?(:sleep)
p Object.new.respond_to?(:exit)
begin; Process.exit(1, 2); rescue ArgumentError => e; puts e.message; end
