def t(label)
  puts "#{label}: #{yield.inspect}"
rescue Exception => e
  puts "#{label}: raised #{e.class}: #{e.message.lines.first&.chomp}"
end
require "sqlite3"
db = SQLite3::Database.new(":memory:")
t(:create) { db.execute("create table t (id integer primary key, name text, v real, b blob)") }
t(:insert) { 5.times { |i| db.execute("insert into t (name, v, b) values (?, ?, ?)", ["n#{i}", i / 2.0, i.odd? ? nil : "xあ"]) }; [db.last_insert_row_id, db.changes, db.total_changes] }
t(:select) { db.execute("select * from t where id > ? order by id", [2]) }
t(:named) { db.execute("select :a, @b", { "a" => 1, "b" => "z" }) }
t(:hash) { db.results_as_hash = true; r = db.execute("select id, name from t limit 1"); db.results_as_hash = false; r }
t(:stmt) { s = db.prepare("select name, v from t where id = ?"); r = (1..3).map { |i| s.reset!; s.bind_param(1, i); s.step }; [r, s.columns, s.types, s.column_count, s.close.class, s.closed?] }
t(:each) { a = []; db.execute("select id from t") { |r| a << r[0]; break if a.size == 3 }; a }
t(:bad_sql) { db.execute("selec 1") }
t(:constraint) { db.execute("insert into t (id) values (1)") }
t(:function) { db.create_function("twice", 1) { |f, x| f.result = x * 2 }; db.get_first_value("select twice(21)") }
t(:function_raise) { db.create_function("boom", 0) { |f| raise KeyError, "boom" }; db.execute("select boom()") }
t(:agg) { db.create_aggregate("cat", 1) { step { |c, x| c[:s] = (c[:s] || "") + x.to_s }; finalize { |c| c.result = c[:s] } }; db.get_first_value("select cat(name) from t") }
t(:tx) { db.transaction { db.execute("delete from t"); raise "undo" } }
t(:after_tx) { db.get_first_value("select count(*) from t") }
t(:types) { db.execute("select 1, 2.5, 'a', null, x'0001', 9223372036854775807") }
t(:big) { db.execute("insert into t (name) values (?)", [2**70]) }
t(:busy) { db.busy_handler { |n| false }; db.busy_timeout(10); :ok }
t(:many) { db.transaction { 500.times { |i| db.execute("insert into t (name) values (?)", ["m#{i}"]) } }; db.execute("select name from t where name like 'm%'").flatten.map(&:size).sum }
t(:close) { db.close; [db.closed?, (db.execute("select 1") rescue $!.class)] }
puts "done"
