[Float, Integer, Symbol, NilClass, TrueClass, FalseClass, Method, UnboundMethod, MatchData].each do |c|
  begin
    c.new
    puts "#{c}: made one"
  rescue NoMethodError => e
    puts "#{c}: #{e.message}"
  end
end
