a = (1..10).to_a
p a.shift(3), a, a.pop(2), a
p a.shift(0), a.pop(0), a.shift(99), a, a.pop(5), a.shift
b = [1, 2, 3]
p b.pop(10), b
begin; [1].shift(-1); rescue ArgumentError => e; p e.message; end
begin; [1].pop("x"); rescue TypeError => e; p e.message; end
begin; [1].shift(1, 2); rescue ArgumentError => e; p e.message; end
