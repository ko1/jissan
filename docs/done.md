# 済みの記録

`docs/todo.md` の整理で、済みの項目をここへ移す（文面は変えない。元の節見出しの下に、新しい順）。

## user 依頼

- **user 依頼（2026-11-27）の残り**: Makefile の `JOBS ?= 2`（「混んだ機械なので並列を少なく」）を残すか決める。並行度は資源で決める決まり（~/ruby/src/agent-process/PROCESS.md §5）と合わない。README の「What runs」が古い（heap オブジェクト・GC・Proc はもう入っている）
  - 済み（2026-11-27）: `JOBS ?= 2` は 2 のまま（user「まぁ2でいいのでは？」、CLAUDE.md に記録、55e385f）。README は 68f311f で更新（lead が 9 行を CRuby master と照合して一致を確認）。

## Ruby の機能

- 2026-11-27 Fiber（fiber-1、merge 39f4ad9）: saruby 式の機械スタックの切り替え、`Vm::ec`、Fiber ごとの状態（再帰の guard・`missing_reason`・`$!`）。`unsafe` は `fiber_os.rs` だけ（docs/unsafe.md）
- 2026-11-27 `opt_*` を無くても動く形に（opt-1、merge 39210fd）、再帰した構造（rec-1、merge 7a7add9）
- 2026-11-27 Float の最小限（fl-1、merge 108236c）: flonum とヒープの Float、リテラル、Integer と混ぜた算術と比較、`floor` / `round` など、`format` / `String#%`、`Process.clock_gettime`（docs/float.md）
- 2026-11-27 control frame stack（cfs、merge 72135bb）: docs/frames.md 段 1〜5
- 2026-11-27 core-7（merge 752bb52）: `method_missing`（4fcd25b。inline cache が外れた経路だけで `Method::Missing` を返し、cache には入れない。builtin からの send・演算子の遅い経路・`super` も）、ブロックの引数 1 個が Array でないときの `to_ary`（71c0662）、`$!` の読み取り専用（a7945a9）。命令の追加なし、builtin は private な `Kernel#method_missing` だけ。残りは todo「core-7 の残り」
- 2026-11-27 core-6（merge e5b92bc）: rescue / ensure の `$!` と引数なしの `raise`（3b14721）、`respond_to_missing?`（758877e）、空の `**h`（f33b345）、`to_array` が `to_ary` を呼ぶ（bc1c7f9）、`while` の `break v` / `next v` と `redo`（3c14d6b）、`NoMatchingPatternKeyError#key`（468bcfc）、`A::B` が Object の定数を見ない（ea16e47）、演算子の遅い経路の可視性（5520788）、クラス変数の "is overtaken"（6c21ba2）。命令の追加なし。残りは todo「core-6 の残り」
- 2026-11-27 core-5（merge 1e98dda）: パターンマッチ `case/in`・`expr => pattern`・`expr in pattern`（9291161。既存の命令だけで展開、命令の追加なし。`Array#deconstruct`・`Hash#deconstruct_keys`・`NoMatchingPatternError`・`NoMatchingPatternKeyError` を足した）、`Kernel#===` を CRuby の `rb_equal` に（9c82523）。残りは todo「core-5 の残り」
- 2026-11-27 core-4（merge 69be3eb）: `def` の中の `def`（f3aa320。`define_method` は字句的なスコープのクラスに定義、`def obj.x` は `define_singleton_method`）、`undef` / `undef_method` / `remove_method`（900caeb、命令 `undef_method`）、`private` / `public` / `protected` / `private_class_method` / `module_function` / `alias_method`（d9d0d48、8b9ab58。可視性は inline cache が外れたときだけ `Vm::send_miss` で検査、send に `fcall` の印）、Proc の中の `yield` と `block_given?`（bc4bbea、`ProcData::outer`）、ブロックの中の引数なし `super`（082a2d5）、`[a, k: v]`（bf92dc4）。残りは todo「core-4 の残り」
- 2026-11-27: feature `gc_at_safepoint` を消した（58dc1ee、user「うん、消していいよ」）。GC は割り当ての中だけで行う
- [x] **メソッド・ブロックの引数の残り** `[P1][M]`（済み 2026-11-27、core-2、845a1d1）: `*rest` の後の必須引数（17 ファイル）とブロックの kw・`&b`（36 ファイル）が通らない。
  （「メソッドの引数」と、「Proc の残り」の中の『ブロックの `&b` 引数とキーワード引数』の重複をまとめた。
  `docs/coverage.md` 2026-11-26 の「36 ブロックのキーワード引数・`&b` 引数」「17 `*rest` の後の必須引数」）
  - 元の「メソッドの引数」: 後置必須引数（`def f(*a, b)`）、ブロックのキーワード引数。
  - 元の「Proc の残り」の一部: ブロックの `&b` 引数とキーワード引数、匿名の `&`（`def f(&) = g(&)`）。
  - 2026-11-27 に確認: `def f(a, *r, b)` は garuby が `not supported yet: parameters after *rest`。
- 2026-11-27 core-3（merge 4a845e1）: `super(*a)`・`yield(*a)`・`return *a`・`when *list`・`rescue *list`・`f(*a, k: 1)`・匿名の `*` / `**`（0bfd225、命令 `checkmatch`）、`*r` の後の左辺と分解する仮引数（b6df9eb、命令 `array_post`）、クラス変数（9edd780、命令 `get_class_variable` / `set_class_variable`、`defined` の `cvar`）、補間つき Symbol（6e7c771、命令 `intern`）、`$x op= v`（f818ba4）、`...` の転送と引数なし `super` の `*rest`・キーワード（9c6a003）。残りは todo「core-3 の残り」
- 2026-11-27 core-2（merge 845a1d1）: `*rest`・省略可能引数の後の必須引数（fc9efda）、ブロック・lambda の `&b`（8014d2d）とキーワード引数（42eaaa8。`Proc#arity` を CRuby の `rb_proc_arity` に合わせた）、`yield` からのキーワード引数（e2b941d。`invoke_block` に `send` と同じ `keywords` の印）、匿名の `&`（7cf5680）、省略可能引数と `*rest` だけのブロックは Array 1 個を展開しない（67b1a8c）。命令の追加なし。todo の「メソッド・ブロックの引数の残り」はこれで済み。残りは todo「core-2 の残り」
- 2026-11-27 core-1（merge 2c286b2）: `&.`（9dac614。`a&.b = v`、`a&.b op= v`、`||=`、`&&=` も）、`defined?`（a11fe2e）、`__FILE__` / `__LINE__` / `$0` / `$PROGRAM_NAME`（dedecf5）、`alias new old`（1afa0f8）、`defined?` と `alias` を `slow_op` の外に出す（5d515a7）。命令は `nil_p`・`defined`・`set_method_alias` を足した（どれも `slow_op`）。残りは todo「core-1 の残り」

## 2026-11-27 の整理（初回）

`[x]` の項目、または本文で「済み」と明記された項目は、`docs/todo.md` に無かった。移したものは 0 件。
コードを見て済んでいそうな項目は移さず、todo に「要確認（stale?）」と根拠を付けて残してある
（例: ユーザ定義クラスのインスタンス、ヒープオブジェクトと GC、`p` に複数引数、`Vm::exceptions`）。
ロードマップ上の済み（`A::B`、`def obj.x`、`class << x`）は `docs/current_goals.md` と
`docs/coverage.md` にあり、fde8655 / 1b807a3。
