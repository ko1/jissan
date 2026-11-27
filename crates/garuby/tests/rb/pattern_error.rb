# NoMatchingPatternError / NoMatchingPatternKeyError and their messages
def try
  yield
rescue NoMatchingPatternKeyError => e
  puts "#{e.class}: #{e.message}"
  p [e.key, e.matchee]
rescue NoMatchingPatternError => e
  puts "#{e.class}: #{e.message}"
end
# several clauses: the message is the subject
try { case 5; in 1 then :one; in 2 then :two; end }
try { case [1, 2]; in [] then 0; in [_] then 1; end }
try { case "x"; in 1 then 1; in 2 then 2; end }
# one clause and no else, and `=>`: why it did not match
try { case [1, 2, 3]; in [a, b]; end }
try { case [1, 2]; in [a, b, c, *]; end }
try { case {a: 1}; in {b:}; end }
try { case 5; in String; end }
try { case [1, 2]; in [1, 3]; end }
try { case {a: 1, b: 2}; in {a: 1, b: 3}; end }
try { case [1, [2, 3]]; in [1, [2]]; end }
try { case "x"; in Integer | Symbol; end }
try { case [1]; in []; end }
try { case nil; in Integer; end }
try { case 5; in Integer => n if n > 9; end }
try { case 5; in n unless n < 9; end }
try { case [1, 2, 3]; in [*, 9, *]; end }
try { case 1; in []; end }
try { case 1; in {}; end }
try { case({a: 1}); in {}; end }
try { case({a: 1, b: 2}); in {a: 1, **nil}; end }
try { 5 => 1 }
try { [1, 2] => [x] }
try { {a: 1} => {b:} }
try { {a: {c: 1}} => {a: {c: 2}} }
try { {a: {c: 1}} => {a: {d:}} }
try { 5 => ^(2 + 2) }
p(5 => Integer)
p(NoMatchingPatternError.superclass, NoMatchingPatternKeyError.superclass)
# with an else there is nothing to raise
p(case [1, 2, 3]; in [a, b] then :no; else :else_taken; end)
