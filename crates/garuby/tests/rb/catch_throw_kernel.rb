p catch(:a) { throw :a, 42 }
p catch(:b) { 7 }
p catch { |t| throw t, "fresh" }
p (catch(:outer) { catch(:inner) { throw :outer, "deep" }; "no" })
p (begin; throw :nope, 1; rescue UncaughtThrowError => e; "caught: #{e.class} #{e.message} #{e.tag.inspect} #{e.value}"; end)
p (begin; throw :x; rescue => e; e.class.ancestors.include?(ArgumentError); end)
# rescue => e does not stop a throw; ensure runs
r = catch(:t) do
  begin
    begin
      throw :t, :thrown
    rescue => e
      :rescued
    ensure
      puts "ensure"
    end
  end
end
p r
# a thrown tag that is not caught here goes on to the outer catch; throw with no value
p catch(:o) { catch(:i) { throw :o }; 1 }
# after a catch ends its tag is gone
catch(:gone) { 1 }
p (begin; throw :gone; rescue UncaughtThrowError => e; e.message; end)
# the block's value
p catch(:v) { [1, 2].each { |x| throw :v, x * 10 if x == 2 }; :none }
p catch(:s) { :not_thrown }
