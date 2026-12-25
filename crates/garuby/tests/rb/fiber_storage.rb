def t(l); r = yield; puts "#{l}: #{r.inspect}"; rescue Exception => e; puts "#{l}: #{e.class}: #{e.message}"; end
t("none") { Fiber[:a] }
t("set") { Fiber[:a] = 1 }
t("inherit") { Fiber.new { Fiber[:a] }.resume }
t("child set not visible") { Fiber.new { Fiber[:a] = 2; Fiber[:a] }.resume + Fiber[:a] }
t("storage nil") { Fiber.new(storage: nil) { Fiber[:a] }.resume }
t("storage hash") { Fiber.new(storage: {b: 5}) { [Fiber[:a], Fiber[:b]] }.resume }
t("storage bad") { Fiber.new(storage: 3) { }.resume }
t("storage str key") { Fiber.new(storage: {"x" => 1}) { }.resume }
t("copy at new") { f = Fiber.new { Fiber[:a] }; Fiber[:a] = 9; f.resume }
t("storage") { Fiber.current.storage }
t("storage other") { Fiber.new { }.storage }
t("storage=") { Fiber.current.storage = {c: 1}; [Fiber[:c], Fiber[:a]] }
t("storage= bad") { Fiber.current.storage = {"c" => 1} }
t("storage= nil") { Fiber.current.storage = nil; Fiber[:c] }
t("nil val") { Fiber[:z] = 1; Fiber[:z] = nil; Fiber.current.storage }
t("key type") { Fiber["a"] }
t("no block") { Fiber.new }
t("backref") { "abc" =~ /b/; Fiber.new { $~ }.resume }
t("nested") { Fiber[:n] = 1; Fiber.new { Fiber[:n] += 1; Fiber.new { Fiber[:n] += 1 }.resume }.resume }
GC.start
t("many") { 200.times.map { |i| Fiber[:i] = i; Fiber.new { Fiber[:i] }.resume }.sum }
