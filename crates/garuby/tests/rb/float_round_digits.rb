p 1.15.round(1), 1.005.round(2), 2.675.round(2), 3.14159.round(3), -3.14159.round(3), 0.5.round, 1.5.round, -2.5.round
p 12345.6789.round(-2), 12345.6789.round(-5), 15.0.round(-1), -15.0.round(-1), 2.4.round(0), 1.23456.round(20)
p 1e300.round(2), 0.1.round(1), 100.0.round(2), 1.0.round(1).class, 1.5.round(0).class, 1234.5.round(-2).class
p (1.0 / 0).round(2)
begin; (1.0 / 0).round; rescue FloatDomainError => e; p e.message; end
begin; 1.5.round("x"); rescue TypeError => e; p e.message; end
