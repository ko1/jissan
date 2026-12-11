t = Time.at(1, 500, :nsec)
p t.ceil(nil).nsec, t.floor(nil).nsec, t.round(nil).nsec, t.ceil(2.9).nsec
begin
  t.ceil("1")
rescue TypeError => e
  p e.message
end
