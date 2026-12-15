# A frozen Time still answers (freeze fills its civil-date cache first); utc on a UTC Time is self.
x = Time.at(0, 123456789, :nsec).utc
x.freeze
p x
p x.utc
p x.year
