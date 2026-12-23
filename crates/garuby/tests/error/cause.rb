def deep(n) = n == 0 ? raise("a\nb") : deep(n - 1)
begin
  begin
    deep(20)
  rescue
    1 / 0
  end
rescue
  raise ArgumentError
end
