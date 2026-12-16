# ENV: only our own keys (the rest of the environment depends on the machine)
p ENV.class, ENV.to_s, ENV.respond_to?(:fetch)
p ENV["FIX4_A"]
ENV["FIX4_A"] = "alpha"
ENV.store("FIX4_B", "beta")
p ENV["FIX4_A"], ENV["FIX4_B"]
p ENV.key?("FIX4_A"), ENV.has_key?("FIX4_C"), ENV.include?("FIX4_B"), ENV.member?("FIX4_B")
p ENV.fetch("FIX4_A")
p ENV.fetch("FIX4_C", "dflt")
p ENV.fetch("FIX4_C") { |n| n + "!" }
begin; ENV.fetch("FIX4_C"); rescue KeyError => e; p e.message; end
p ENV.delete("FIX4_B"), ENV.delete("FIX4_B"), ENV.delete("FIX4_B") { |n| "no #{n}" }
p ENV["FIX4_B"]
ENV["FIX4_A"] = nil
p ENV["FIX4_A"], ENV.key?("FIX4_A")
p ENV.update("FIX4_X" => "1", "FIX4_Y" => "2").equal?(ENV)
p ENV.merge!({"FIX4_X" => "9"}) { |k, o, n| o + n }.equal?(ENV)
p ENV["FIX4_X"], ENV["FIX4_Y"]
p ENV.merge!("FIX4_X" => nil).equal?(ENV), ENV.key?("FIX4_X")
p ENV.keys.include?("FIX4_Y"), ENV.values.include?("2")
p ENV.to_h["FIX4_Y"], ENV.to_hash["FIX4_Y"], ENV.to_h.class
p ENV.to_a.include?(["FIX4_Y", "2"])
pairs = []
ENV.each { |k, v| pairs << [k, v] if k.start_with?("FIX4_") }
p pairs
pairs = []
ENV.each_pair { |pair| pairs << pair if pair[0].start_with?("FIX4_") }
p pairs
p ENV.each_key { }.equal?(ENV), ENV.each_value { }.equal?(ENV)
p ENV.value?("2"), ENV.has_value?("nope"), ENV.value?(1)
ENV["FIX4_K"] = "fix4-unique-value" # a value like "2" may match another variable of the caller (SHLVL=2)
p ENV.key("fix4-unique-value"), ENV.rassoc("fix4-unique-value"), ENV.assoc("FIX4_Y"), ENV.assoc("FIX4_Q")
p ENV.size == ENV.keys.size, ENV.empty?
a = ENV["FIX4_Y"]
p a.equal?(ENV["FIX4_Y"])
begin; ENV["FIX4\0"] = "x"; rescue ArgumentError => e; p e.message; end
begin; ENV["FIX4_Z"] = "x\0"; rescue ArgumentError => e; p e.message; end
begin; ENV[1]; rescue TypeError => e; p e.message; end
begin; ENV["FIX4_Z"] = 1; rescue TypeError => e; p e.message; end
begin; ENV.freeze; rescue TypeError => e; p e.message; end
begin; ENV.nonesuch; rescue NoMethodError => e; p e.class; end
ENV.replace({"FIX4_ONLY" => "1"})
p ENV.to_h
p ENV.inspect
