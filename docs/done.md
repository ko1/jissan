# 済みの記録

`docs/todo.md` の整理で、済みの項目をここへ移す（文面は変えない。元の節見出しの下に、新しい順）。

## user 依頼

- [x] 関門に cycles か store-to-load forward（`ls_stlf`）を足すか → 足さない。ときどき sp4 で測る（user 2026-11-28「まぁ、時々 sp4 などでちゃんと計ってってやればいいよ。そんなに毎回厳密にはからないでも。時間かかるしね。」、CLAUDE.md「計測機と排他」）
- [x] doc-1 が見つけた不具合（core-10 で済み）: `Insn::can_raise` が `SplatArray` を出ないとしているが、VM は Integer でない Range で `TypeError` を出す。`begin; [*("a"..)]; rescue TypeError; end` が捕まえられずに落ちる。ほかに `can_raise` が真で VM は出さないもの（`intern`・`new_env`・`new_lambda`・`define_method`）は try の辺が余分なだけ。`get_constant` / `get_constant_from` が `const_missing` を呼ぶか未確認
- [x] core-10（merge 983875e）: 取り込みの推移（include / prepend / extend がモジュールの取り込んだものも、CRuby の順で。循環は ArgumentError、モジュールへの取り込みは既に取り込んでいるクラスにも届く）、同じモジュールが ancestors に 2 回あるときの `super`（フレームの flags の上位ビットに「何番目の出現か」、`op_super` は cold。`super_duplicate_module` の STRESS の timeout が消えた）、`method_added` / `singleton_method_added`（そのメソッドを定義するまで hook を探さない）、特異クラスの特異クラス、特別なグローバル変数の型検査と `global_variables`、`already initialized constant` の警告（`$VERBOSE` / `$DEBUG` は false で始まる）、`instance_methods` の仲間・`__id__`・`Symbol#<=>`・`Module#const_set`、splat が例外を出せる（`can_raise`）と終わりの無い Range の RangeError。builtin を足した: `global_variables`、`method_added` / `singleton_method_added`（何もしない）、`instance_methods` / `public_` / `private_` / `protected_instance_methods`、`__id__`、`Symbol#<=>`、`const_set`。agent の報告（rubyharness 846785f）: `make test` PASS 4802 → 5133、STRESS 4796 → 5127、no-opt 4802 → 5133、why.rb の ok 302 → 325、命令数 fib −0.15 %・tak +0.16 %・gcd / while ±0
- [x] `require "rbconfig"` / `require "monitor"`（rbc-1、user 2026-11-28「saruby に合わせとくといいかな？」）: `require.rs` の `EMBEDDED` から読む（起動の費用 0、空のスクリプトの命令数は前後で同じ）。`monitor.rb`: Fiber を owner にした Ruby の `Monitor` と `MonitorMixin`（saruby の `monitor.rb` と同じ形）。`rbconfig.rb`: 固定の表（saruby の fallback と同じ。bindir / ruby_install_name は garuby 自身、rubylibdir などは照合先）。feature は `$LOADED_FEATURES` に照合先と同じ path で入り、2 回目は false。CRuby の既定の起動（RubyGems あり）は 1 回目から false、garuby は `--disable-gems` の形（1 回目 true）のまま
- [x] core-9（merge fe2846d）: `RUBY_VERSION` / `RUBY_PLATFORM` / `RUBY_RELEASE_DATE` / `RUBY_PATCHLEVEL`（ビルド時に照合先から）・`RUBY_ENGINE = "garuby"`・`File::SEPARATOR` / `ALT_SEPARATOR` / `PATH_SEPARATOR`、`define_method`（block / Proc / Method / UnboundMethod、`Method::Proc` と `Vm::bmethods`、フレームの `BMETHOD`）・`define_singleton_method`・`Module#instance_method`・main の `define_method`・`def` の外の引数なし `super` の RuntimeError、`singleton_class` / `singleton_methods` / `singleton_class?`、`Module#prepend`・`included` / `extended` / `prepended` / `inherited` hook・`ancestors` / `included_modules`、`Exception#backtrace`、ブロック付きの `class_eval` / `module_eval` / `class_exec` / `module_exec` / `instance_eval` / `instance_exec`、`for *a in c`、`BasicObject`（Object の superclass、`initialize` / `==` / `equal?` / `!` / `!=` / `__send__` / `instance_eval` / `instance_exec` / 既定の `method_missing`）。すべて「テストに要る最小限」の builtin として足した。BASSAN の命令は変えていない。agent の報告: why.rb の ok 271 → 309（rubyharness 846785f）、命令数は全ベンチ +0.3〜0.5M（起動の費用）。agent の終わりの関門は memory 不足で止まり、lead の m20 で取った
- [x] core-8（merge b2e5526）: 隣り合う文字列リテラルの式展開（why.rb 74 ファイル）、`for` ループ（18）、`Class.new(sup) { }` / `Module.new { }`（85、CRuby の `CREF_PUSHED_BY_EVAL` に当たる eval scope）、`Kernel#extend`（33、`include A, B` の順も直した）、定数の `op=` / `||=` / `&&=` と `ShareableConstantNode`、`alias $a $b`（隠しメソッド `__alias_global`、YARV の `core#set_variable_alias`）、Proc の中の `break`、block の中の `def o.x` / `class m::C` のコンパイラの panic。agent の報告: 同じ rubyharness の版（81fe9ce）で `make test` PASS 3663 → 3835、why.rb の ok 247 → 269（ok から落ちたもの無し）、命令数 fib −1.2 %・tak −1.3 %・gcd 約 −1.2 %・while ±0（減った理由は未確認、`slow_op` の配置の副作用と agent は推測）。builtin を 2 つ足した（`Kernel#extend`、`__alias_global`）
- [x] oc-3（merge 26be0d1）: `Struct`（`Struct.new` は Rust、インスタンスの側の `struct.rb` は最初の `Struct.new` でコンパイル、起動の費用 0）と `-r`。**Optcarrot が素のまま動く**: `garuby bin/optcarrot --benchmark -f 180 examples/Lan_Master.nes` が checksum 59662（agent の 2 回、負荷のある開発機で 24.7 s / 23.1 s、参考値）。`make test` PASS 3407 → 3620（agent）
- [x] req-1（merge 65669b8）: `require` / `require_relative` / `load` / `-I` / `__dir__`、`$LOADED_FEATURES` / `$LOAD_PATH`、LoadError / SyntaxError（docs/require.md 10 章）。コードは leak の単位（段 1 で `Rc` も測った: leak は fib −2.96 %・tak −3.37 %・gcd −2.92 %・while ±0、`Rc` は fib +2.51 %・while +11.3 %、agent の各 3 回）。agent の報告: Optcarrot は lib をまとめずに `garuby shim.rb bin/optcarrot --benchmark -f 180 …` で checksum 59662（shim は `Struct` の代わり 3 行と `load ARGV.shift`）、`make test` PASS +10（同じ rubyharness の版で 3397 → 3407）
- [x] （2026-11-27 20:32 JST 済み、user「まあいいよ」で rubyharness f5d95a2、ローカル commit のみ）`tools/run_specs.rb` が `*.tmp.rb` と `*_tmp_<pid>.rb` を集めない。**訂正**: 下で「別の実行が作った」と書いたのは違い、`toplevel_def_object_1103.rb` 自身が `__dir__` に書いて消すファイルで、並行する別の実行がそれを拾っていた。クラッシュした実行の残り（`syntax_check_warnings_tmp_*.rb` 7 本）もテストとして流れていた（計 8 本が外れるので、PASS の数は前後で比べるとき注意）。`t/hand` に残っている `argf_*` / `io_tmp_*` / `rp_tmp_*` は `.rb` でないので集まらない（消していない）
- [x] re-1（merge 2f028bc）: Regexp の間に合わせ（user 2026-11-27「もうちょっと待とうか」「間に合わせるためにインチキ実装くらい作ろうか」。`regexp_stub.rs`、自前のバックトラックの matcher、ASTrust のものが来たら置き換える）、MatchData、`$~` / `$1`..`$9` / `$&` など、`Kernel#Integer`。agent の報告: Optcarrot は本物の `Config::Parser` で起動し、残りの避け方は `opt.rb` の `MethodDef = Struct.new(...)`（`--opt` だけで使う）の 1 行と `require` の bundling だけ。`-f 180` が checksum 59662。`make test` PASS 2986 → 3396、why.rb の ok 215 → 236。命令数は起動の +160K だけ
- [x] oc-2（merge 74542a6）: 定数への多重代入（#3）、属性代入の式の値、`Object#method` と Method / UnboundMethod（#9、`method.rs`）、ブロックなしの反復が Enumerator を返す（#18、prelude の `Enumerator`、`next` / `peek` / `rewind` は Fiber で）。agent の報告: Optcarrot は避け方 #2・#4・#7 だけで `-f 180` が checksum 59662、`make test` PASS 2967、why.rb の ok 200 → 215。命令数は prelude が大きくなった起動の分で全ベンチ +3.6M（空のスクリプト 12.9M → 16.4M）、gcd はさらに約 +6M（原因は未調査）
- [x] Fiber（fiber-1、merge 39f4ad9。saruby 式、`unsafe` は `fiber_os.rs` の 10 操作で docs/unsafe.md に記録。Optcarrot は Fiber の避け方なしで `-f 180` が checksum 59662（agent の 2 回）。切り替え 1 往復 1,485 命令・約 550 cycles（CRuby 1,028 命令・約 290 cycles、開発機）。残り: 終わっていない Fiber を参照が無くなっても回収しない（表が root、`run_main` の終わりまで残る）、`Fiber#kill`・`Fiber[]` / storage・`blocking:`・scheduler・`#inspect`、`docs/unsafe.md` 2.1 の検査していない決まり 5 つ、Miri は流せない（naked asm）、x86-64 Linux だけ）
- [x] control frame stack（cfs、merge 72135bb。段 1〜5: フレームの列、Ruby から Ruby への send / super / yield で Rust が再帰しない、`unwind`、builtin のフレームと raise の時点の backtrace、`MAX_FRAMES` = 10,000 とネイティブスタックの検査、スレッドのスタック 1 GB → 256 MB。命令数 fib −3.7 %・while −6.5 %・tak −3.0 %・gcd −2.7 %（agent の計測）。残り: クラス本体・`binary`・`ToS`・`checkmatch`・`method_missing`・`call_proc` はまだ入れ子の `run`、Rust だけの再帰（`flatten`、入れ子の Array の `inspect`）に深さの検査が無い、`default_visibility` / `missing_reason` を Fiber ごとにするかは Fiber の段で、prelude のメソッドの段の backtrace を CRuby の `<internal:...>` と比べていない、SystemStackError の段数の表示が CRuby と違う）
- [x] `require` / `require_relative` を実行時に読んでコンパイルする作り（設計は docs/require.md、req-0。実装は req-1、上）
- [x] `tests/run.rs` の子プロセスに 60 秒の timeout（fa-1、e3fcc7b）
- [x] File の `binread`・`basename`・`extname`、ARGV（user 2026-11-27「3 つとも進める」。fa-1、efe33b1 で済み）。残り: ENOENT 以外の errno は `Errno::EACCES` などではなく `SystemCallError`、`File` は prelude の 3 つだけで実処理は Kernel の private な `__file_*`、スクリプトのパスは UTF-8 だけ。`docs/optcarrot.md` 2 節の「ARGV を渡す口が無い」は古くなった。上流の差: `File.basename(nil, 1)` の TypeError を master は suffix、4.0.10 は path から検査する（garuby は 4.0.10 と同じ）。Optcarrot は ARGV を読んだうえで、次は `FloatNode` で止まる
- [x] Float の最小限（user 2026-11-27「最小限を入れる」: flonum、四則演算・比較・`floor` / `round`・`to_s`・`"%.2f"`・`Process.clock_gettime`）。fl-1、merge 108236c。設計は docs/float.md。Optcarrot は Float の避け方を外して `-f 180` が checksum 59662（CRuby と同じ、agent の 1 回）。残り: Float の演算命令の速い経路、`Float::INFINITY / NAN / MAX`（9 ファイル）、`Math`（4）、`round(n)` / `floor(n)`（3）、`Float()`（3）、`Rational`（`2 ** -1`、RationalNode で止まるファイルが 12 → 43）、`Complex`、`divmod`、`coerce`、`Float#fdiv`、`%g` / `%a` / `%<name>` / `%{name}`、`Process.clock_gettime` は garuby の起動からの秒（CRuby は絶対の値。差は同じ）。新しく WCRASH: `hash_recursive`・`inspect_recursive`・`recursive_hash_eq_1122b`（FloatNode の先まで進んで、再帰した構造の Rust の再帰で落ちる。既存の `*_recursive` と同じ）。上流の差: 比較できないときの文面に master は ": coercion was not possible" が付く（4.0.10 は付かない。garuby は 4.0.10 の形）
- [x] 中核: 定数への多重代入（ConstantTargetNode、oc-2）、Fiber（fiber-1）
- [x] builtin（user の判断なしで足す分、Optcarrot に要る最小限。bi-1 で済み。`Object#method` だけ残り）: Integer の `& | ^ ~ << >> []`・`step`、Array の `fill`・`uniq!`（ブロック）・`slice!(s, n)`・`[]=(s, n, ary)`・`rotate!`・`pack("C*")`、String の `split`・`tr`・`bytes`・`sum`、Hash の `compare_by_identity`、Module の `const_get`、Object の `method`（Method オブジェクト）
- [x] Fiber の設計（docs/frames.md 8 章。実装は上の fiber-1）。Optcarrot の `PPU#run` が `Fiber` を使う（ブロックの入れ子の中から中断）ので、Fiber の土台になる形で
- [x] Optcarrot で何が止まるかの調べ（コードに触らない）: `docs/optcarrot.md`（oc-1、2026-11-27）。止まった理由 20 個（中核 2・builtin 14・Float 1・Regexp 2・IO 1）。Ruby の shim と避け方を入れた 1 ファイルで、garuby は `-f 180` を CRuby と同じ checksum 59662 で完走した
- [x] **user 依頼（2026-11-27）** `[P1][S]`（済み 2026-11-27、core-4 のマージ 69be3eb の直後の commit）: 「うん、消していいよ」— feature `gc_at_safepoint`（safepoint で GC する比較用の変種）を消す。
  - 経緯: user「え、Gc safepoint じゃない実装にするんじゃなかった？」に、既定は割り当て時 GC で、feature は比較用の変種と答え、「比較をもうしないなら feature ごと消して関門からも外せる」と提案した返事
  - 済み: CLAUDE.md のビルド構成と関門から外した。走行中の core-4 の agent にも伝えた
  - 残り（core-4 のマージ後に lead が行う。`vm.rs` が重なるため）: `crates/garuby/Cargo.toml` の feature、`vm.rs` の `cfg!(feature = "gc_at_safepoint")` の 2 か所と冒頭のコメント、`docs/gc.md` の記述、下の「GC」節の「safepoint 方式との比較」の項目を閉じる、`~/ruby/src/ideas/idea/gc-at-safepoint-not-alloc.md` に garuby 側で変種を消したことを書く
- **user 依頼（2026-11-27）の残り**: Makefile の `JOBS ?= 2`（「混んだ機械なので並列を少なく」）を残すか決める。並行度は資源で決める決まり（~/ruby/src/agent-process/PROCESS.md §5）と合わない。README の「What runs」が古い（heap オブジェクト・GC・Proc はもう入っている）
  - 済み（2026-11-27）: `JOBS ?= 2` は 2 のまま（user「まぁ2でいいのでは？」、CLAUDE.md に記録、55e385f）。README は 68f311f で更新（lead が 9 行を CRuby master と照合して一致を確認）。

## Ruby の機能

- [x] （oc-2 で済み）**属性代入の式の値が違う**: `p(a.foo = 5)` と `p(a[1] = 2)` が setter の戻り値を出す（CRuby は 5 と 2）。コンパイラが `CALL_NODE_FLAGS_ATTRIBUTE_WRITE` を読んでいない。テストで多そう
- [x] **`block_given?` を命令にしている**（済み 2026-11-27、opt-1: `opt_block_given` と builtin `Kernel#block_given?`） `[P3][M][推定]`: 再定義されると CRuby と違う。
  受け手なし・引数なしの `block_given?` は
  `block_given` 命令にコンパイルする（再定義されると違う）。`Kernel#block_given?` を
  呼ぶ側のフレームの block を見られるようにすれば send に戻せる。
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

## 表現・命令

- [x] **`opt_*` を「無くても動く」ものにする** `[P1][M]`（済み 2026-11-27、opt-1、merge 39210fd。残り: fib / tak / gcd が 1 呼び出し約 1 命令（+0.15 %）増えた（`slow_op` の send の経路のレジスタ割り当て、callgrind で `run_body` は同じ）、`send(:block_given?)` と `method(:block_given?).call` は CRuby と比べていない、`defined yield` と super の site が `--dump` で仮の名前 `:+` を出す）（user 2026-11-27「YARV で opt_ は、『なくても動く』（なぜならただのメソッドだから）、というのがあります。bassan でもそうしたいな。」。決まりは CLAUDE.md の特有の注意）。lead が見たいまの状態（2026-11-27、72135bb）:
  - 演算子の 11 命令（`plus` 〜 `neq`）と `not`: 遅い経路は `Vm::binary` が `lookup_entry` でメソッドを引いて呼ぶ（可視性・`method_missing` は core-6 / core-7 で揃えた）。ただし inline cache が無く、send と同じ経路ではない。名前に `opt_` が付いていない
  - `block_given` 命令: 受け手なし・引数なしの `block_given?` を命令にしている。`block_given?` を再定義すると CRuby と違う（下の「`block_given?` を命令にしている」と同じ）。「無くても動く」にならない
  - Integer の再定義は `integer_redefined` のフラグ 1 つ（演算子ごと・クラスごとではない。Float の速い経路を足すときに要る）
  - やること: 名前を `opt_plus` などに、各 `opt_*` に send と同じ呼び出しの情報（名前・call site・inline cache）を持たせて遅い経路を send にする、コンパイラに `opt_*` を出さない切り替え（例: `--no-opt` か環境変数）を入れて `cargo test` と `make test` を両方で流す、`block_given` を `opt_block_given` 相当にする（`Kernel#block_given?` が再定義されていなければ速い経路）か send に戻す、再定義のフラグを演算子ごと・クラスごとにする
  - この後に足す `opt_and` / `opt_or` / `opt_ltlt` / `opt_aref` / `opt_aset` などは、この形で足す

## GC（docs/gc.md）

- [x] **safepoint 方式との比較** `[P3][L]`（閉じた 2026-11-27: user の判断で feature `gc_at_safepoint` を消した。案は ideas に未計測のまま残す。下の「ファイルが無い」は誤り: `~/ruby/src/ideas/idea/gc-at-safepoint-not-alloc.md` はある）: `gc_at_safepoint` feature の速さを測る。
  既定は ASTro / ASTrust と同じ割り当て時 GC。`gc_at_safepoint`
  feature で safepoint 方式にできる（builtin は両方で正しい規約で書く）。どれだけ速くなるかを
  将来測る（`~/ruby/src/ideas/idea/gc-at-safepoint-not-alloc.md`）。
  （2026-11-27 に確認: `~/ruby/src/ideas/idea/` に `gc-at-safepoint-not-alloc.md` は無い。`ideas/` 以下に `garuby-*` は
  `measuring/garuby-release-lto.md` と `shipped/garuby-linear-code.md` だけ。要確認（stale?））

## 2026-11-27 の整理（初回）

`[x]` の項目、または本文で「済み」と明記された項目は、`docs/todo.md` に無かった。移したものは 0 件。
コードを見て済んでいそうな項目は移さず、todo に「要確認（stale?）」と根拠を付けて残してある
（例: ユーザ定義クラスのインスタンス、ヒープオブジェクトと GC、`p` に複数引数、`Vm::exceptions`）。
ロードマップ上の済み（`A::B`、`def obj.x`、`class << x`）は `docs/current_goals.md` と
`docs/coverage.md` にあり、fde8655 / 1b807a3。
