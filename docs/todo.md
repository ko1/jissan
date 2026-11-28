# TODO

- **user 依頼（2026-11-28）** `[P1][M]`: 「CRuby (yjit, zjit) との比較を入れておいてね。」「ベンチマークは sp4 でやってね（sp3 でもいいけど）」— fib / tak / loop / gcd と Optcarrot を garuby・CRuby master（インタプリタ・YJIT・ZJIT）で sp4 で、ベンチごとに。**済み**（bench-1、`~/ruby/src/trials/2026-11-28-garuby-vs-cruby-jit/`、artifact https://claude.ai/artifact/3ge35JXhQykJ9sMQfNiuy2）。Optcarrot `-f 180` の fps 中央値: garuby 14.2、CRuby 59.5、YJIT 305、ZJIT 322（n = 5）
  - [ ] `[P3][L][推定]` **fib / tak が 11-26 の版より遅い**（bench-1 が見つけた）: sp4 の時間で fib 0.652 → 1.245 s、tak 2.014 → 3.820 s（b2bf1f5 の binary と 32b976b の binary、同じ日に同じ機械で）、gcd は 1.166 → 0.754 s と速くなった。lead が開発機で命令数を確かめた: fib 13.69G → 19.32G（+41 %）。~~merge ごとの命令数は前の merge とだけ比べていたので、積み重なった分を見落とした~~（lead の推測、perf-1 で**撤回**: 増えたのは agent の手順の前、2026-11-26〜27 の直接の commit で、1 呼び出し 437 → 705.5 命令の頂点は 1b807a3。agent の merge はどれも ±0 か減らした）。perf-1（`~/ruby/src/trials/2026-11-28-garuby-call-path-regression/`）の結論:
    - 命令数の主な段: 69f1b1b ブロック（+78 / 呼び出し）、c879b0d heap と GC（+50、`class_of` が関数呼び出しに・`Heap::get`）、c28a06e 呼ばれる側のレジスタを毎回 nil で埋める（+37、外す実験で 51 減る）、6c1d403（`class_of` 20）、`check_arity` が関数呼び出し（22）。LTO の効果は小さい（master で 0〜2 %）
    - **時間が延びた原因は別**: 658ca62（`slow_op` を外に出した）は命令数 −7.5 % だが cycles は fib +10 %・gcd +20 %。`slow_op(op: Op, …)` が op を値で受け、毎回スタックに書いて読み直す（store-to-load forward が 1 呼び出し 21.7 → 42.0）。命令数だけ見る検査ではこれが改善に見えた
    - [x] perf-2（merge fa9d9d7、`~/ruby/src/trials/2026-11-28-garuby-slow-op-copy/`）: `slow_op` が op を読み直す、inline cache を参照で読む、`leave` がフレームを copy しない。sp4 の時間（n = 10、中央値）: fib 1.228 → 0.948 s、tak 3.882 → 2.894 s、gcd 0.761 → 0.525 s、loop 0.777 → 0.563 s、Optcarrot `-f 180` 14.1 → 16.3 fps。11-26 の binary より fib 1.46 倍・tak 1.44 倍まだ遅い（gcd・loop は速い）。PASS は 3 つの形とも変わらず（agent）。残り: nil で埋める（51 / 呼び出し）、`reload!`（46）、`reg!` の長さの検査（約 40）、dispatch の既定の腕、`class_of` の関数呼び出し、`opt_send(op: Op)` の値渡し、`unwind` のフレームの copy。どれも opus の作業（token の決まりの間は止める）。rubyharness の FAIL 行の合計は同じ binary でも揺れる、`regexp_deep_match_fiber_1115` は照合先の側で揺れる
    - [x] （もとの項目）**perf-2: `slow_op` が `code.ops[pc - 1]` を読み直す**（patch は trials の `patches/slow-op-reads-op.patch`、2 行）。開発機の cycles の中央値: fib −13 %・tak −17 %・gcd −34 %・loop −38 %（命令数は −0.7〜3.5 %）。`make test` / STRESS は未。sp4 で測り直す。nil-1（`run` に触る）の後
    - [ ] `[P3][L][推定]` 次の候補（perf-1 の順位）: nil で埋めるのを最初の GC 点より前に読みうるレジスタだけにする（51 / 呼び出し、docs/gc.md の理屈を先に確かめる）、呼び出しの経路の struct の丸ごとの copy（フレームの 48 バイト、cache の 40 バイト）と Send の後の `reload!`、レジスタの読み書きのたびの配列の長さの検査（約 40 / 呼び出し）、dispatch の既定の腕（2 / op） 重複: 「GC」節の「フレームのレジスタを毎回 nil で埋める」
  - [ ] `[P3][M][推定]` bench-1 の残り: garuby に `ENV` が無く ruby-bench の harness が動かない、`loop` ベンチはトップレベルのループで JIT が何もコンパイルしない（JIT と比べるならメソッドの形が要る）、sp4 の CRuby master は 2026-11-25 のまま、YJIT の fps が harness（285–287）と `--benchmark`（299–305）で違う理由は未確認
- **user 依頼（2026-11-28）** `[P1][S]`: 「BASSAN 命令リファレンスは最新？　命令の順番がバラバラなので、カテゴリごとにまとめてほしい。」— lead の確認: 最新でない。`enum Insn` のうち 17 命令（`new_array` / `splat_array` / `concat_array` / `new_hash` / `new_range` / `new_env` / `outer_env` / `block_proc` / `new_lambda` / `new_string` / `concat_strings` / `to_s` / `get_instance_variable` / `set_instance_variable` / `singleton_class` / `get_constant_from` / `set_constant_in`）に表の行が無い。**済み**（doc-1、merge 2d3f149）: 60 命令すべてに行、8 つの種類ごとの表、古い記述（`get_local` の書式、5b 章の環境、8・9 章）を直した。マージのたびに `ruby tools/check_bassan_doc.rb` で抜けを見る
- **user 依頼（2026-11-28）** `[P1][M]`: 「nil_p 命令っているの？　nil ならジャンプ、みたいな命令のほうがよくない？」— lead の調べ: `nil_p` を出すのは `a&.b`（compile.rs `safe_navigation`）と pattern の `deconstruct` の cache の 2 か所だけで、どちらも直後が `branch`。線形コードでは `NilP` は `slow_op` にあり、`a&.b` 1 回で `slow_op` を 1 回通る。YARV は `branchnil`。lead は「A: SSA は `nil_p` + `branch` のまま、線形コードで `branch_nil` にまとめる（JISSAN を Ruby から離しておくため）/ B: bassan の terminator に `branch_nil` を足して `nil_p` を消す」を出し、user「ん－、Ruby 特化でいいや。別言語作る余裕無さそうだから。」→ **B**（JISSAN は Ruby 特化でよい、design.md 2）。コンパイラと `run` に触るので core-10 の後。`branch_nil` は `run` に置く単純な命令、命令数を測る、bassan.html と `tools/check_bassan_doc.rb` を通す。**済み**（nil-1、merge fa937dd）: bassan の `Term::BranchNil`、`nil_p` は消した。agent の報告: nil の `a&.b` 1 回で −81 命令、fib / tak −0.15 %。lead の m22（rubyharness da30995）: PASS 5134 / STRESS 5128 / no-opt 5134、WCRASH 1・STRESS の timeout 1（`fiber_pool_reuse`）はもとから
  - [ ] `[P1][M][推定]` core-10 の残り: `$stdout` / `$stderr` の「must have write method」（IO が無い。`respond_to_missing?` も見る）、`Exception#backtrace_locations`（8 ファイル）、特異クラスの中の定数の警告の名前、モジュールを `class A` で開いたときの TypeError に「previous definition」が付かない、`instance_methods` の順が intern 順、終わりの無い Range の `first(n)`、`"a".."c"` の splat は TypeError のまま、clone した object が特異クラスを共有すると `singleton_method_added` の受け手を間違えうる、`Integer#positive?`・`Module#methods`（85 の fileutils）、`cargo test --release` で heap のテストが落ちる（debug だけで通る、master でも）。lead がマージで気づいたもの: `$x = v` が毎回 `set_global_checked` を通り、変数名の `String` を作って照合する（グローバル変数を多く書く負荷で遅い、未計測）。`SUPER_SKIP_SHIFT` = 8 はフレームの flags（いまは 16 まで）と重ならないことを compile 時に検査していない。`Heap::find_of_class` はヒープの全走査（`singleton_method_added` のときだけ）
  - [x] core-11（sonnet、merge 66b1574）: `$@`（`$!.backtrace`、代入は `set_backtrace`、`$!` が無ければ ArgumentError）、`Exception#cause` と `raise` の `cause:`、`defined?($1)` / `$&` / `$~` など（一致があるときだけ）。builtin を足した: `Exception#cause`、`Exception#set_backtrace`。agent の報告: `make test CAT=exception` PASS 51 → 66、命令数 ±0.001 %。lead: build の警告 0、`cargo test --workspace` 通る。全体の `make test` は回していない（メモリ）
  - [ ] `[P1][M]` core-11 の残り: garuby 自身が出す例外（`rescue` の中の `ZeroDivisionError` など）に cause が付かない（handler で遅れて作るので `$!` が戻っている。コンパイラの `$!` の扱いに触る）、循環した cause（CRuby は `a` の複製を投げる）、3 引数の `raise` と `cause:` 以外のキーワード、捕まえない例外の表示に cause が出るか未比較。cause と set_backtrace の値は `@` の無い隠し ivar（`cause`、`__backtrace__`）に持つ。Hash のキーの String を複製して freeze する件は、garuby に frozen の状態が無い（`freeze` は何もしない）ので見送り
  - [x] core-12（sonnet、merge d93f28e）: core-10 の残りのうち lead が気づいた 2 つ。`SUPER_SKIP_SHIFT` とフレームの flags の重なりを compile 時に検査（flags の一覧は手書きなので、flag を足したら assert にも足す）、ふつうの `$x = v` は名前の String を作らない（`$g = i` を 1,000 万回で −3.6 % 命令、まだ 1 回 636 命令）。fib / tak / gcd / loop ±0.0003 %（agent）。lead: build の警告 0
  - [x] core-13（sonnet、merge ddcc313）: 下の 7 本の最初の差を直した。TypeError の文面に書いた名前（別名）、`$-0` / `$-F` / `$-d` / `$-v` / `$-w` を別名に、`Module#const_source_location`、`$VERBOSE = true` で未定義のグローバルを読むと `Warning.warn`（prelude に `Warning` モジュール、`warn` だけ）、`$x ||= v` は読まない、`$.` を Integer に・`$VERBOSE` を true / false / nil に、`$*` などを読み取り専用に。`CAT=gvar` の PASS 行 48 → 65（agent）。lead: `cargo test --workspace` 通る（agent は一度 3 つ落ちたのを見て再現しなかった）。7 本とも最後までは通らない: IO オブジェクト（`$stdout` が nil）、`eval`、Regexp の stub の外、`String#encode`、バッククォート（XStringNode）と Thread が要る
  - [x] core-14（sonnet、merge 8bd6e7c）: core-13 の残りのうち、定数の再代入の警告を `Warning.warn` に、`Warning[]` / `[]=` / `categories`、`$-W`、`$0 = obj` の `to_str`、`$PROGRAM_NAME` を `$0` の別名に。ついでに `can_raise` から `SetConstant` / `GetGlobal` を外した（警告が例外を出しうる）。lead: `cargo test --workspace` 通る
  - [x] core-15（sonnet、merge 24d4385）: `Kernel#warn`（`uplevel:`・`category:`、`Warning.warn` を通る。それまで garuby に無かった。rubyharness で `warn` を使うファイルは 64）、`$/`・`$,`・`$;`・`$\` に nil 以外を入れたときの非推奨の警告（`Warning[:deprecated]` のときだけ）、`Warning.warn` の arity -1。lead: `cargo test --workspace` 通る。`CAT=warning` / `gvar` の PASS は変わらず（`warning_stderr_1122` は `stringio` が要る）
  - [x] core-16（sonnet、merge d5c6bfe）: `Warning` と `Kernel#warn` を prelude から Rust の builtin に移した（ふるまいは同じ。違い: 再帰した Array を `warn` に渡すと `[...]`、`Warning.[]` を再定義しても `warn` は見ない、エラーの backtrace に prelude の行が無い）。lead が測った空のスクリプト: 19.6M → 17.30M 命令（core-14 の前の 17.3M に戻った）。`cargo test --workspace` 通る、build の警告 0
  - [x] core-17（sonnet、merge 7c0d870）: `Exception#backtrace_locations`（結果の Array は exception に保存して毎回同じものを返す）、`Kernel#caller` / `caller_locations`、`Thread::Backtrace::Location`（`path` / `lineno` / `label` / `base_label` / `absolute_path` / `to_s` / `inspect`）。`Thread` は中身の無いクラスとして定義した（`defined?(Thread)` が真になる。rubyharness で見るのは 1 ファイル）。`backtrace_locations` で止まっていた hand の 9 本のうち 3 本が照合先と同じに。`CAT=exception` PASS 66 → 70（agent）。lead: `cargo test --workspace` 通る。起動 +30K 命令
  - [x] core-18（sonnet、merge 929f4aa）: `Kernel#methods` / `public_methods` / `private_methods` / `protected_methods`、`Integer` / `Float` の `positive?` / `negative?`、`set_backtrace` に Location の Array（`backtrace_locations` はそれを返す）。agent の報告: CAT の PASS が exception 66 → 74、kernel 47 → 54、method 121 → 129、object 28 → 35（落ちた PASS 無し）。fileutils を使う 31 本のうち 18 本が `methods` で止まっていて、いまは `fileutils.rb:2590` の `Array#&` で止まる（「85 本」は core-10 の agent の数え方）。lead: `cargo test --workspace` 通る
  - [x] core-19（sonnet、merge c59d8cb）: `Array#&` / `#|`、`Method#parameters` / `UnboundMethod#parameters`（コンパイラが持つ引数の文字列から）、`Array#map!` / `collect!`。fileutils を使う 29 本のうち 17 本が `fileutils.rb:2591` の `Array#compact!` で止まるところまで進んだ（PASS はまだ増えない）。lead: `cargo test --workspace` 通る
  - [x] core-20（sonnet、merge 3a74cd3）: `Array#compact!`、`String#intern`、`warning_cat_warn` は再定義された `Warning.warn` の arity が 1 でないときだけ `category:` を渡す（CRuby の error.c と同じ。エラーの文面で見分けるのをやめた）。`require "fileutils"` の 15 本のうち 14 本は `fileutils.rb:2666` の String の `module_eval`（`eval` が要る）で止まる。1 本は `String#encode`。lead: `cargo test --workspace` 通る
  - [x] core-21（sonnet、merge f9d2c81）: `tools/why.rb` の上位から、`dup` / `clone`（Plain・String・Range、`initialize_copy`）、`String#+@` / `-@`、`String#[]` / `slice` の (start, len)・Range・部分文字列、Enumerable の `min` / `max` / `min_by` / `max_by(n)`・`find` / `detect(ifnone)`・`tally(h)`（prelude）、`GC.start`（次の割り当てで collect）/ `GC.count`。agent の報告: 最後まで走るファイル 364 → 421、CAT の PASS は hash 229 → 1807 など。lead: `cargo test --workspace` 通る
  - [ ] `[P2][S]` core-21 の残り: **新しい WCRASH** `range_nmin_stream_1125`（`(1..2**40).min(2)` が `sort` で全要素を作ろうとして約 8 TB の割り当てで abort。前は ArgumentError。`(1..2**40).to_a` も同じ危険）、新しい TIMEOUT `range_min_super_bt_label_1019`（終わりの無い Range の `max` / `min` にブロック）。`max(n)` / `max_by(n)` は同点の順が CRuby と違いうる。起動 +418K 命令（prelude の省略可能引数、+2.4 %）。why.rb の上位で残した大きいもの: String の `eval` 123+31、Rational 84、Bignum 49+12、`refine` 40、`stringio` 36、Encoding 31（+ `force_encoding` 26・`b` 25・`encode` 22）、Regexp の `sub` / `gsub` 39+24、`frozen?` 30（frozen の状態が要る）、`private_constant` 27（`GetConstantFrom` に検査が要る）、Time・Set・Data
  - [x] 全体の関門 m25（lead、master f9d2c81 = core-15〜21、rubyharness b87c3ff）: PASS 10580 / STRESS 10559 / no-opt 10580（m24 は 5212、rubyharness の版も変わった）。WCRASH 2（もとからの `range_huge_fixnum_walk_1125` と core-21 の `range_nmin_stream_1125`）
  - [x] core-22（sonnet、merge 1551446）: core-21 の退行を直した。`min` / `max` / `min_by` / `max_by(n)` は全部を sort せず n 個を保つ（Rust の `Array#__nbest`、候補は root した Array）、`Range#min` / `max` を CRuby どおり（終わりの無い・始まりの無い Range の RangeError）、`Range#first(n)` / `last(n)` は Range を全部作らない、`Array.new` / `range_to_vec` は 2^32 要素を超えると ArgumentError（CRuby は NoMemoryError、garuby に無い）。`range_nmin_stream_1125` は WCRASH → 最後まで（同点の順だけ違う）、`range_min_super_bt_label_1019` は TIMEOUT → `Module#set_temporary_name` で止まる。`CAT=range` PASS 51 → 96。prelude 版は起動 +2.1M だったので lead が Rust に移させた（最終 +23K）。lead: `cargo test --workspace` 通る。`timeslice_busy_main_1123t` は Thread が無いため（`Thread.new` のブロックが走らない）と分かったので known-hangs に入れた（084456a）
  - [x] core-23（sonnet、merge 108bbb1）: `Array#shift(n)` / `pop(n)`、`String#to_i(base)`、`Float#round(digits)`（`half:` は無い）、`Numeric`（Integer と Float の superclass、`BUILTIN_CLASSES` の末尾 47 番に足した）。agent の報告: 最後まで走るファイル 427 → 429、CAT の PASS は array 187 → 216・float 29 → 46・numeric 8 → 15、新しい CRASH / TIMEOUT 無し、起動 +16K。lead: `cargo test --workspace` 通る
  - [ ] `[P2][S]` core-23 の残り: `Numeric` に `Comparable` を include していない（起動 +150K のため）、「wrong number of arguments」の残り（`Hash#default(key)`・`String#downcase(:ascii)`・`Proc#call`・Struct / Data / Thread の `initialize`）。次の候補（why.rb）: `Data` 24、`Time` 21、`Set` 23、`Dir` 16、`TracePoint` 16、`lazy` 17、Class / Module の `dup` 17、ブロック付き `Enumerator.new` 12
  - [ ] `[P3][S]` core-22 の残り: `blk_ord` の「comparator returned nil」の文面は block を呼ぶ前に読んだ値で作る（GC で動いていれば名前を間違えうる、lead の監査）、`Module#set_temporary_name`、`(..5).max(2)` は TypeError（CRuby は `[5, 4]`）、Float の Range、`Numeric` が無い
  - [x] （もとの項目、core-22 で調べた）`[P2][S]` m25 で新しい TIMEOUT: `timeslice_busy_main_1123t`（3 つの形とも。どの merge からかは未確認、core-17 の `Thread` 定義か core-21 で先に進んだか）、`range_min_super_bt_label_1019`（core-21）、STRESS だけ `fiber_suspended_weak_1120`（もとからの `fiber_pool_reuse_1122` と同じく、終わっていない Fiber を回収しないためと推定）。known-hangs には足していない
  - [ ] `[L]` **fileutils の次は String の `eval`**（14 本）。コンパイラと VM に触る大きな作業なので、token の決まりの間は止める
  - [x] （もとの項目）`[P2][S]` fileutils の次: `Array#compact!`（17 本）、その先は未確認。`String#sub` / `gsub` / `encode`、Rational と XString のリテラル。`&` / `|` は `uniq` と同じ O(n·m) の `eql` の走査（大きい Array で遅い）。`Method#parameters` が入ったので、core-15 の `Warning.__cat_warn`（いまは Rust の `warning_cat_warn`）の「ArgumentError の文面で見分ける」やり方を `parameters` で置き換えられる
  - [ ] `[P2][S]` core-17 の残り: `set_backtrace` に Location の Array を渡すと TypeError（CRuby は受ける、`exception_backtrace_from_locations.rb`）、`base_label` は label の文字列から作る。残りの 6 本の最初の差は backtrace そのもの: `refine` が無い、`Hash#[]` のフレームが余計（default proc）、FrozenError を出さない、`public_send` のフレーム、`send` のフレームが `Kernel#send` と出る（CRuby は呼ばれた先）
  - [ ] `[P2][S]` core-15 の残り（起動の費用の件は core-16 で済み）: `Warning.__cat_warn` は `Method#parameters` が無いので、プログラムの `warn(msg)` が `category:` を取らないことを ArgumentError の文面で見分けて呼び直している（壊れやすい）、`print` が `$\` を見ない、`StringIO` / `Method#parameters` / `private_method_defined?` が無い。**起動の費用がまた増えた**: 空のスクリプト 18.2M → 19.6M 命令（+7.6 %）。core-14 と合わせて 17.3M → 19.6M（+13 %）。prelude の `Warning.__puts` などを Rust に移せば減る（agent の案）
  - [x] （もとの項目）core-14 の残り: `$/`・`$,`・`$=` の非推奨の警告、`Warning.warn` の arity が CRuby と違う（-2 と -1）、`Array#frozen?` が無い、`Kernel#warn` の `category:`。**起動の費用が増えた**: prelude の `Warning` で空のスクリプト 17.3M → 18.2M 命令（+5 %、全ベンチ +0.87M）。起動の費用の項目（prelude を毎回 parse・compile）と合わせて見る
  - [x] （もとの項目、core-13 で調べた）rubyharness の `CAT=gvar` / `special_gvar` の hand のテスト 7 本（`gvar_alias_runtime_1127`、`gvar_alias_type_error_1021`、`gvar_or_assign_no_warning`、`gvar_reassign_fast`、`gvar_special_1122b`、`gvar_uninitialized_warning`、`special_gvar_scope_1123c`）が master でも落ちる（core-12 の agent が見つけた、理由は未調査）。`$g = i` の 1 回 636 命令の残りの内訳も未
  - [x] 全体の関門 m24（lead、master 1948b2e = perf-2〜core-14、rubyharness b906a5a）: PASS 5212 / STRESS 5206 / no-opt 5212、WCRASH 1（`range_huge_fixnum_walk_1125`）・STRESS の timeout 1（`fiber_pool_reuse_1122`）・REF_TIMEOUT 1（`uniprop_forms_1125p2`）はもとから。新しい落ち・timeout は無し
  - [x] （もとの項目）`[P2][S]` 未計測の関門: perf-2 のマージ（fa9d9d7）の lead の m23 は素の `make test`（PASS 5134）の後、`STRESS=1` と `--no-opt` の途中でメモリ不足で止められた（agent は 3 つとも PASS が変わらないのを見ている）。core-11 も全体は未。メモリに余裕があるときに全体を 1 回

- **user 依頼（2026-11-27）** `[P1][L]`: 「builtin を増やさない方針の見直し 以外を全部やって」— lead の候補 3 つのうち、control frame stack と JIT なしで Optcarrot の 2 つ。`docs/current_goals.md` に順序と builtin の扱い（lead の解釈）を書いた
  - [ ] `[P1][M][推定]` core-8 の残り: `for *a in c`（左右が空、1 ファイル）、`Class.new` の `inherited` hook と Module の子クラスの `.new`、ブロックの中のクラス変数（CRuby と未比較）、`extended` hook と `prepend`（21 ファイル）、特別なグローバル変数の型検査（`$stdout = 1`、`$/ = 3` の TypeError）・`global_variables`・`English`、別名があると `set_global` が毎回空かを見る、定数の `already initialized constant` の警告と `shareable_constant_value` で freeze しない、Proc の `break` の生存の判定が block の 5 つの値の比較（同じメソッドのフレームで同じリテラルの後の呼び出しに break しうる、CRuby は LocalJumpError、未検査）、`break from proc-closure` の backtrace に `Proc#call` の行が余計。lead がマージで気づいたもの: `eval_scopes` / `eval_index` / `crefs` が（クラス, 外のスコープ）ごとに伸び続ける（`Class.new { }` をループで回すと漏れる）、`__alias_global` に Symbol でないものを渡すと `unreachable!()` で panic（`send(:__alias_global, 1, 2)`）。`slow_op` が小さな変更に敏感（DefineMethod の分岐で fib +200M など、agent が 3 つ避けた。commit message に記録）。**core-9 で済み**: `for *a in c`、`inherited` / `extended` hook と `prepend`、`__alias_global` の panic（TypeError に） 要確認（stale?）: 「別名があると `set_global` が毎回空かを見る」の `set_global` は `set_global_checked`（crates/garuby/src/vm.rs:1616）になった。特別なグローバル変数の型検査・`global_variables`・`extended` hook と `prepend`・`already initialized constant` の警告は core-9 / core-10 で入った（done.md）
  - [ ] `[P1][M][推定]` core-9 の残り: bmethod の `Method#inspect` に引数と場所が無い、bmethod の中のブロックの label が `block (2 levels) in A#m`（CRuby は `<class:A>`）、`bmethods` と eval scope を解放しない（クラス自体も解放しないので一緒に）、特異クラスの特異クラスは NotImplementedError、`singleton_methods` の順が intern 順（CRuby はメソッド表の順）、prepend したモジュールが include したものを展開しない（`include` と同じ欠け）、`method_added` hook を呼ばない、`Exception#backtrace` は毎回新しい Array・`set_backtrace` / `backtrace_locations` / 3 引数の `raise` が無い、String の `class_eval` / `instance_eval` は `eval` が要る（85 の fileutils は `private_instance_methods` と String の `module_eval` で止まる）、`Symbol#<=>` / `String#sub` が無い、`BasicObject#__id__` が無い、照合先なしでビルドすると `RUBY_VERSION` など 4 つが未定義（sp4 で確かめる）、`tools/why.rb` が `file:N:in '…':` を落とさず同じ理由が分かれる（req-1 の残りと同じ）。agent の数え方で ok から落ちた 3 ファイル（`cvar_toplevel_block_1028`、`instance_eval_str_cvar_1120` / `_nested_1121`）は String の `instance_eval` の NotImplementedError が bare `rescue` で拾われないため（もとから出力は違っていた） 要確認（stale?）: `method_added` hook・`Symbol#<=>`・`BasicObject#__id__`・`private_instance_methods`・特異クラスの特異クラスは core-10（983875e）で入った（先頭の core-10 の項、done.md）
  - `[P2][M][推定]` control frame stack の残り（済みの部分は done.md の「user 依頼」の cfs、merge 72135bb）: クラス本体・`binary`・`ToS`・`checkmatch`・`method_missing`・`call_proc` はまだ入れ子の `run`、Rust だけの再帰（`flatten`、入れ子の Array の `inspect`）に深さの検査が無い、`default_visibility` / `missing_reason` を Fiber ごとにするかは Fiber の段で、prelude のメソッドの段の backtrace を CRuby の `<internal:...>` と比べていない、SystemStackError の段数の表示が CRuby と違う
  - `[P2][L][推定]` Fiber の残り（済みの部分は done.md の「user 依頼」の fiber-1、merge 39f4ad9）: 終わっていない Fiber を参照が無くなっても回収しない（表が root、`run_main` の終わりまで残る）、`Fiber#kill`・`Fiber[]` / storage・`blocking:`・scheduler・`#inspect`、`docs/unsafe.md` 2.1 の検査していない決まり 5 つ、Miri は流せない（naked asm）、x86-64 Linux だけ
  - `[P2][M][推定]` 再帰した構造（rec-1、2026-11-27）: `inspect` / `join` / `flatten` / `==` / `eql?` / `hash` / `puts` に CRuby の `rb_exec_recursive` と同じ guard。たどり中の表は `builtins.rs` の thread-local（object の id で持つ、LIFO の `Vec`）。**Fiber の段で Fiber ごとの文脈に移すこと**（Fiber の切り替えで LIFO が崩れる）。残り: `recursive_hash_eq_1122b.rb`（Struct）、`recursive_and_lazy.rb`（`Array#<=>` / `Object#<=>`）、`array_1124c.rb` は止まらなくなったが Encoding と `to_str` / `to_ary` の coerce が無く DIFF、`Hash#hash` は id のまま（内容でない）
  - [ ] `[P2][L][推定]` re-1 の残り（間に合わせなので ASTrust の Regexp が来るまで最小限）: `$~` が Fiber ごとでメソッドのフレームごとでない（呼んだメソッドの match が呼び出し側の `$~` を上書きする。フレームごとにすると呼び出しの経路に触る）、`sub` / `gsub` / `scan` / `split(/re/)`、`MatchData#values_at` / `regexp`、`$~ =`、リテラルは評価のたびに Regexp を作る、`Regexp.new` の再定義がリテラルに効く、後読み・atomic・`\p{}`・`\k<n>` は NotImplementedError、matcher の 2 億 step の上限（超えると RegexpError）、`(a*)*b` のような入れ子の量指定は指数的、コンパイル済みの表（thread-local の cache）が無制限に伸びる（式展開した Regexp を作り続けると漏れる）。`docs/optcarrot.md` の #2・#4・#7 の記述は古い
  - [ ] `[P2][M][推定]` oc-3 の残り: 名前の無いクラスの名前は `name` / `to_s` / `inspect` で定数を探して付ける（定数の代入では付けない。`SetConstant` で付けると fib +1.5 %）ので、`class_name` を直接使うエラーの文面などには空の名前が出うる。同じクラスを 2 つの定数に入れたときにどちらの名前になるかは HashMap の順。`Struct.constants` に内部の `__Loaded` が見える、メンバーの値が `@a` の ivar（`instance_variables` に出る）、`Struct.new("Name")` とブロック、`hash` / `eql?` / `to_h` / `dup`、再帰した `inspect`。`-r` の一覧は thread-local（`Vm` に置くと fib +1.35 %、理由は未確認）。Optcarrot の `--opt` は `File.read` で止まる
  - [ ] `[P2][M][推定]` req-1 の残り: `load` をループで回すと単位が漏れる（`Rc` にして GC で外すのは docs/require.md 8.2）、`LoadError#path`、`load` の `wrap`、`Rc` の版で while が +11 % の理由と leak の版で減った理由（未確認）、Optcarrot を GC stress で（`-f 1` でも 10 分を超えた）、symlink・別の Fiber から同時に require・`$LOADED_FEATURES` を Ruby から書き換えたとき。捕まえない例外の複数行のメッセージで `(Class)` の位置が CRuby と違う（もともと）。`why.rb` の正規化が `file:N:in '…':` に合わず `undefined method require` が別々に数えられる（`tools/`）。`build.rs` がビルド時に照合先の ruby（`~/ruby/install/master/bin/ruby`）に `rubylibdir` を聞いて埋め込む（無い機械では stdlib の道が空。`GARUBY_RUBYLIBDIR` / `GARUBY_REF_RUBY` で変えられる）。sp4 でビルドするときは確かめる。`Code` は `pool` を持って 152 バイト（テストの上限も 152）
  - [ ] `[P2][M][推定]` rbc-1 の残り: 照合先の本物の `rbconfig.rb` を流せない理由 = `RUBY_VERSION` / `RUBY_ENGINE` などの定数が無い、`File.dirname`、`String#chomp!` / `dup`、Regexp の `gsub`（ブロック付き、`RbConfig.expand`）、`Regexp.quote`、`String#[](regexp)`。`RbConfig.expand` / `fire_update!` と `$(var)` の展開は無い。Monitor: Thread が無いので `wait` は timeout なしだと ThreadError（CRuby は fatal）、timeout 付きは待たずに false、`obj.extend(MonitorMixin)` は `extend` が無くて通らない、`Thread::Monitor` / `Thread::ConditionVariable` / `Mutex` が無い。`ThreadError` は monitor.rb が無ければ定義する。埋め込みは `$LOAD_PATH` より先に当たるので、`-I` の先に置いた自前の `monitor.rb` / `rbconfig.rb` を読まない（lead がマージで気づいた）。`__rbconfig_paths` が Kernel の private メソッドとして見える 要確認（stale?）: `RUBY_VERSION` / `RUBY_ENGINE` などの定数は core-9（fe2846d）で入り、`Kernel#extend` は core-8（b2e5526）で入った（done.md）。この 2 点は古い
  - [ ] `[P2][M][推定]` core-9 のマージで lead の m20（rubyharness 561422f）が STRESS で新しく timeout した 2 つ（known-hangs には足していない）: `super_duplicate_module.rb` は素でも `W#initialize` の `super` が自分を呼び続けて SystemStackError（同じモジュールが ancestors に 2 回あるとき、`super` が最初の出現の後から探す。CRuby は iclass ごと。prepend が入って届くようになった。core-10 の項目 1 に渡した）。`fiber_pool_reuse_1122.rb` は `RUBY_PATCHLEVEL` で止まらなくなって 10,000 個の Fiber の Enumerator まで進み、STRESS で 5 分を超える（素は 1.2 s で `GC` 定数で止まる）。lead の推定（未計測）: 終わっていない Fiber を回収しない（fiber-1 の残り）ので GC のたびに全部をたどる 要確認（stale?）: `super_duplicate_module.rb` は core-10 の項目 1 で直り、STRESS の timeout が消えた（core-10 の記述）。`fiber_pool_reuse_1122.rb` は core-10 の m22 でも STRESS の timeout として残っている
  - [ ] `[P2][M][推定]` oc-2 の残り: `Enumerator.new { |y| }`（Yielder、why.rb で 7 ファイル）、引数付きの `Integer#step` が ArithmeticSequence でない、`StopIteration#result` を持たない、`size` が CRuby と違って nil のもの（`Range#step`、limit なしの `step`）、`Method#to_proc` の arity が -1、`attr_*` と prelude のメソッドの `Method#inspect` に場所が無い、モジュールの特異メソッドが `Module(Kernel)#puts` と出る。prelude を大きくした起動の費用（+3.5M 命令）と gcd の +6M の原因
  - [ ] `[P2][M][推定]` Optcarrot を JIT なしで動かす。docs/optcarrot.md 4 節の分類で: 要確認（stale?）: oc-3（26be0d1）で Optcarrot は素のまま `-f 180` が checksum 59662 で動く（done.md）。下の子項目は bi-1 の残りだけが open
    - `[P2][M][推定]` bi-1（2026-11-27、merge は下の「済み」）の残り: `step` のブロックなし（Enumerator が要る）、`pack` は `"C*"` だけ（ほかの書式は NotImplementedError = ScriptError なので `rescue => e` で拾われない。`to_str_mismatch_1122.rb` が「最後まで走る」から外れた）、`Integer#[]` の 2 引数・Range、`fill` のブロック、`tr` は受け手を UTF-8 として読み直す（不正なバイトは置換文字）、Integer のビット演算の命令化（YARV の `opt_and` / `opt_or` / `opt_ltlt`。`run` に触る）。既存の不具合: `1 + :a` の文面（CRuby は ":a can't be coerced"）、`String#inspect` の `\0`（エンコーディングが無い）、`include` したモジュールが取り込んだモジュールを祖先に含めない（`const_get` の中だけ探す）、循環した `include` を拒まない。上流の差: `Numeric#step` の比較できない step / limit の文面、`String#tr` の引数 1 つ、nil を Integer にするときの文面（master と 4.0.10 で違う） 要確認（stale?）: `step` のブロックなし（Enumerator）は oc-2（74542a6）、「`include` したモジュールが取り込んだモジュールを祖先に含めない」は core-10（983875e）で入った（done.md）
    - `[P2][L][推定]` Float の最小限（fl-1、merge 108236c）の残り（済みの部分は done.md の「user 依頼」）: Float の演算命令の速い経路、`Float::INFINITY / NAN / MAX`（9 ファイル）、`Math`（4）、`round(n)` / `floor(n)`（3）、`Float()`（3）、`Rational`（`2 ** -1`、RationalNode で止まるファイルが 12 → 43）、`Complex`、`divmod`、`coerce`、`Float#fdiv`、`%g` / `%a` / `%<name>` / `%{name}`、`Process.clock_gettime` は garuby の起動からの秒（CRuby は絶対の値。差は同じ）。新しく WCRASH: `hash_recursive`・`inspect_recursive`・`recursive_hash_eq_1122b`（FloatNode の先まで進んで、再帰した構造の Rust の再帰で落ちる。既存の `*_recursive` と同じ）。上流の差: 比較できないときの文面に master は ": coercion was not possible" が付く（4.0.10 は付かない。garuby は 4.0.10 の形）
    - `[P2][S][推定]` File の `binread`・`basename`・`extname`、ARGV（fa-1）の残り（済みの部分は done.md の「user 依頼」）: ENOENT 以外の errno は `Errno::EACCES` などではなく `SystemCallError`、`File` は prelude の 3 つだけで実処理は Kernel の private な `__file_*`、スクリプトのパスは UTF-8 だけ。`docs/optcarrot.md` 2 節の「ARGV を渡す口が無い」は古くなった。上流の差: `File.basename(nil, 1)` の TypeError を master は suffix、4.0.10 は path から検査する（garuby は 4.0.10 と同じ）。Optcarrot は ARGV を読んだうえで、次は `FloatNode` で止まる 要確認（stale?）: Optcarrot は oc-3（26be0d1）で素のまま動くようになった（最後の一文は古い）
    - Regexp は既定の起動では通らない（`--opt` と、コマンドラインの `-bf` 形の解析だけ。`config.rb:138`）
  - [ ] `[P3][L][推定]` 起動の費用: prelude を毎回 parse とコンパイルする（空のスクリプトで 16.4M 命令、oc-2 の後）。builtin を prelude に足すたびに全ベンチの命令数が上がる
  - 統合（元は core-6（2026-11-27、e5b92bc）の残りの項目）: 起動時のコストは prelude の大きさにほぼ比例する（18 行で約 0.2M 命令）

- **user 依頼（2026-11-27）** `[P1][M]`: 「テスト中の異常な待ちは生産性を下げるので注意してください」
  - 観測（2026-11-27、core-1 の agent のログ）: 1 機能ごとに関門を全部回して 28〜41 分（`make test` 6.5〜15 分、`make test STRESS=1` 17〜26 分）。約 2 時間半の作業のうち 2 時間強が関門の待ち。開発機は別 session の負荷で load 25〜30（16 コア）
  - 原因の候補（どれがどれだけかは未計測）: (1) STRESS の全体を commit ごとに回した、(2) ハングするテストが timeout まで待つ（通常 4〜5 本 × 15 秒、STRESS 7 本 × 120 秒: `puts_recursive_array`、`range_huge_walk2_1125`、`range_minmax`、`range_minmax_endless`、`array_1124c`、`array_join_recursive`、`deep_nested_eq_stack_1124` など）、(3) `JOBS ?= 2`（16 コア）、(4) 落ちたテストのコアダンプを apport が処理する
  - 済み: 関門の回し方を CLAUDE.md に書いた（commit ごとは触った範囲、全体と STRESS はまとめて 1 回）
  - `JOBS=8` で 1 回測った（2026-11-27 05:47〜05:59 JST、2c286b2、load 21〜37、core-2 の agent と同時）: `make test` 4 分 02 秒、`make test STRESS=1` 8 分 20 秒。`JOBS=2` のときは 6.5〜15 分と 17〜26 分（別の時刻・別の負荷で、反復なし）。→ user 2026-11-27「並列度は他のセッションも走ってるから低く行きましょう」: `JOBS` は 2 のまま、上げて回さない
  - 2026-11-27 11:1x JST: user「30分まわりっぱなしだけど意図的？」（STRESS の関門で `array_1124c.rb` が 120 秒の timeout まで回っていた）を受けて、timeout まで待つだけの既知の 6 本（STRESS は 7 本）を `tools/known-hangs.list` / `tools/known-hangs-stress.list` に入れ、Makefile の `SKIP_LIST` の既定にした（`make test SKIP_LIST=` で全部走る）。直したら行を消す
  - 2026-11-27 11:16 JST（core-5 のマージ後の関門）: `make test` の通常の実行が、集計の前に rubyharness の `run_specs.rb:78` の `Errno::ENOENT` で落ちた。読もうとした `t/hand/toplevel_def_object_1103_w.tmp.rb` は corpus の外から現れた一時ファイルで、別の実行（同じ `t/` を共有する他の session か agent）が作って消したものとみられる（未確認）。いまも 1 つ残っているが、lead が作ったものではないので消していない。rubyharness の側で、一時ファイルを corpus の外に置くか、glob から外す必要がある（上流の harness の話なので user に報告） 要確認（stale?）: 同じ根の `run_specs.rb` の修正は rubyharness f5d95a2（done.md、上の済みの項）
  - `[P3][S][推定]` `uniprop_forms_1125p2.rb` の TIMEOUT（m13 の `--no-opt`、m14 の通常と `--no-opt` で 1 本）は garuby ではなく CRuby master の照合の実行が遅い（2026-11-27 lead が 1 回測って 102.9 s。garuby は 28 行目の RegularExpressionNode で 0 s で止まる）。Regexp が入って garuby がその先へ進むと、garuby の側も遅くなるか確かめる
  - `[P2][S][推定]` 残り: ハングする既知のテストを `SKIP_LIST` に入れるか STRESS の timeout を縮める。ハングそのもの（再帰した Array の `puts` / `join`、大きい Range）を直す 要確認（stale?）: 「`SKIP_LIST` に入れる」は 2026-11-27 11:1x JST に済み（上の項、`tools/known-hangs.list`）。残りはハングそのものを直すこと

積み残しの課題。分類ごとに、優先度順（P1 が先）。
計測の記録は `~/ruby/src/trials/`、案の採否は `~/ruby/src/ideas/` にある。

印の読み方（2026-11-27 の整理で付けた。見積もりなので lead が直す）:

- 優先度: `[P1]` いまの最優先「言語の中核を広げる」に効くもの、または user 依頼。`[P2]` CRuby 互換・設計の原則（`docs/current_goals.md` の 1〜3）。`[P3]` 性能・計測・保守（同 4、「低い優先度」）。
- 難易度: `[S]` 照合先がはっきりしていて数時間。`[M]` 1 日程度。`[L]` 設計か計測が要る。
- `[推定]`: 項目の文面から読み取れず、整理した agent が推定した印。
- 「要確認（stale?）」: 現状のコードと食い違いそうな項目。根拠を書いてある。消していない。
- 済みの項目は `docs/done.md`。

## 表現・命令

- **命令名** `[P2][S][推定]`: 演算子は YARV の `opt_*` に合わせる方針。今後足す `ltlt`、`aref`、`aset`、
  `length`、`size`、`empty_p`、`succ` なども YARV の名前で。（方針）
- `[P3][S][推定]` opt-1 の残り（済みの部分は done.md の「表現・命令」、merge 39210fd）: fib / tak / gcd が 1 呼び出し約 1 命令（+0.15 %）増えた（`slow_op` の send の経路のレジスタ割り当て、callgrind で `run_body` は同じ）、`send(:block_given?)` と `method(:block_given?).call` は CRuby と比べていない、`defined yield` と super の site が `--dump` で仮の名前 `:+` を出す
- **命令定義の DSL** `[P3][M][推定]`: `Insn`・`Op`・`Inst` 実装・disassembler の手書きの重複を生成にしたい。
  （design.md 5.4）`Insn` と `Op` と `Inst` 実装と disassembler が手書きで
  重複している。命令を足すたびに 4〜5 か所直す。macro か生成にする。
- **`Inst::can_raise` の精度** `[P3][S][推定]`: 大雑把で、rescue の中の block が必要以上に細かく切れる。
  いまは大雑把（`lit` / グローバル変数 / 定数代入以外は全部
  raise し得る扱い）。rescue の中の block が必要以上に細かく切れる。
  （要確認（stale?）: `crates/garuby/src/insn.rs:286` の `can_raise` は `lit` / グローバル変数 / 定数代入のほかに
  `GetLocal`・`NewArray` などの除外も持つ。記述より細かくなっている）
- **dead code elimination** `[P3][M][推定]`: 使われない値が残る。
  使われない値（局所変数の初期値の `lit nil` など）が残る。
- **operand の幅** `[P3][L]`: 線形コードの `Op` を 16 バイトから 8 バイトに縮めたい。
  線形コードの `Op` は operand が `u32`、1 命令 16 バイト。`u16` にすると
  8 バイトに収まる。上限 65,536（1 関数の SSA 値の数）を超える関数用の広い形式か、
  レジスタ割り当てによる slot 再利用が要る。`lit` の 64 ビット即値は定数表へ。
  当面 `u32` のまま。コードが大きいベンチで効くかを先に測る。

## インタプリタ

- **control frame stack** `[P1][L]`: Ruby の 1 呼び出しが Rust の 1 再帰で、backtrace・非局所脱出・Fiber・deopt の土台がない。
  Ruby の 1 呼び出しが Rust の 1 再帰。深さ 10,000 で
  `SystemStackError`、1 GB のスタックのスレッドで動かしている。backtrace、非局所脱出、
  Fiber、deopt の土台になるので早めに。 要確認（stale?）: control frame stack は cfs（merge 72135bb）で済み（done.md）。残りの項目は上の「control frame stack の残り」

- **builtin の呼び出しでフレームを積む費用が 1 回 25 命令** `[P3][M]`（control frame stack の段 4、ec78f19。見積もりは約 15 命令。`array_access.rb` +4.0 %、`aryidx.rb` +4.4 %、`block.rb` +1.8 %、命令数）: user 2026-11-27「今のままでよくて、TODO にいれときましょう」。内訳（agent の逆アセンブル）は深さの検査、`Vec::push` の容量の検査、項目の store 10 個、長さの store、pop。案: (1) builtin のフレームは backtrace に要る項目だけを書く軽い形にする、(2) builtin はフレームを積まず、入れ子の `run` に入るときだけ名前を残す（1〜2 命令の見込み、builtin をまたいだ情報は弱くなる）。`Frame` は 48 バイト（56 バイトだと fib / tak / gcd が少し多く、builtin は 2 命令少ない）

- **夢の選択肢: Rust から VM を一切起動しない** `[P3][L]`（user 2026-11-27「まぁつまんなくはあるんだよね。『絶対に Rust からの VM 起動を許さない』と extreme を狙うのはアリ。だけど、ASTrust と比較しづらくなるから、いいかな。TODO に夢的選択肢としてかいておいて。」）: builtin（Rust）が Ruby のメソッドやブロックを呼び直す経路を無くす（ブロックを呼ぶもの・callback を呼ぶものを Ruby で書くか、Lua の `lua_callk` のように VM に続きを返す形にする）。そうすれば Fiber の切り替えは VM の列の入れ替えだけになり、機械スタックの切り替えも unsafe も要らない（mruby に近い作り。mruby は C 関数をまたぐ yield をエラーにしている）。採らなかった理由: ASTrust（Fiber ごとの機械スタック）と比べにくくなる。今回は saruby 式を採った（docs/current_goals.md）

- **呼び出しの経路が重くなった** `[P3][L]`: 機能を足すたびに、使わない呼び出しも遅くなった（fib で約 100 命令/呼び出し増）。
  ブロック・省略可能引数・super を足すたびに、それらを使わない
  呼び出しも遅くなった。fib で 1 呼び出しあたり約 100 命令増（1c3d621 → 658ca62）。
  `Frame`（5 項目）の値渡し、UNDEF の fill、`class_of`、`slow_op` 経由の呼び出しなどが候補で、
  内訳は未特定（`~/ruby/src/trials/2026-11-26-garuby-call-path`）。 重複: 先頭の「fib / tak が 11-26 の版より遅い」（perf-1 が内訳を出した、`~/ruby/src/trials/2026-11-28-garuby-call-path-regression/`）
- **1 命令あたりの機械語が多い** `[P3][L]`: loop は 1 反復 9 命令で約 266 機械語命令。
  loop は 1 反復 9 命令で約 266 機械語命令（LTO あり、
  線形コード、658ca62）。レジスタアクセスの境界チェック、`Op` の 16 バイト読み込みなどが候補。
  未測定。`run` が大きくなるとホットな変数がスタックに落ちる（6c1d403 で loop +9 %）ので、
  `run` には単純な命令だけを置き、ほかは `slow_op` に出す形を保つ。
- **Integer 再定義チェック** `[P3][M][推定]`: 演算子命令ごとにフラグを読むコスト（fib +2.9 %、loop +6.0 %）を通常経路から消したい。
  演算子命令ごとにフラグを読む（命令数で fib +2.9 %、
  loop +6.0 %）。再定義時に Op 列を書き換える、などで通常経路から消せる。 要確認（stale?）: `integer_redefined` は無く、opt-1（39210fd）で演算子ごとの `redefined: [u16; NBOPS]`（crates/garuby/src/vm.rs:374）になった。「通常経路で毎回フラグを読む費用」の項目としては残る
- **レジスタの境界チェック** `[P3][M][推定]`: `regs[base + i]` の `Vec` 境界チェックを減らしたい。
  `regs[base + i]` が毎回 `Vec` の境界チェックをする。
  フレームを確保するときに一度だけ確認し、以後は安全なスライスで持つ形を検討。
  unsafe は増やさない方針。
- **inline cache の無効化が粗い** `[P3][M][推定]`: メソッド定義のたびに全キャッシュが無効になる。
  `define_method` のたびに全キャッシュが無効になる
  （世代 1 個）。クラスごと・メソッド名ごとにする。
  （`crates/garuby/src/vm.rs:191` の `serial` は「every method definition」で無効化すると書いている。`define_method` に限らない）
- **builtin からの呼び出し** `[P3][S][推定]`: 要確認（stale?）。
  `Object#!=` が `==` を呼ぶときのフレーム位置を
  `builtin_top` で渡している。control frame stack を入れるときに整理する。
  （要確認（stale?）: `grep builtin_top crates/garuby/src` が 0 件。名前が変わったか、もう無い）
- **例外オブジェクトの表が解放されない** `[P3][S][推定]`: 要確認（stale?）。
  `Vm::exceptions` は増える一方。
  ヒープオブジェクトにするまでの仮置き。ブロックからの `break` / `return` も、`ensure` を
  通るたびに 1 項目増える（`ensure` の handler が値として受け取るため）。
  （要確認（stale?）: `Vm::exceptions` というフィールドが `crates/garuby/src/vm.rs` に無い。`c879b0d` で例外は
  ヒープ上（`heap.rs` の `Body::Exception`）になっている）

## Ruby の機能

- **方針（2026-11-26）**: builtin（Array・Hash・String のメソッド、prelude）は増やさない。
  runtime を ASTrust と共有するかは、ASTrust の moving GC ができてから決めるので、それまでは
  テストに要る最小限だけにする。進めるのは言語の中核（コンパイラ・VM）。優先順は
  `docs/coverage.md` の rubyharness の集計（`A::B`、`def obj.x`、`class << x`、`&.`、
  `defined?`、`alias` ...）。

### P1

- **core-7（2026-11-27、752bb52）の残り** `[P1][S]`: `method_missing`・ブロック引数の `to_ary`・`$!` の読み取り専用を入れたときに残したもの（agent の報告）。
  - `alias $a $b`（AliasGlobalVariableNode、2 ファイル。どちらも `$0`・`$;` の特殊なグローバルの別名で、ふつうのグローバルだけ入れても通るファイルが無い。新しい命令が要る） 要確認（stale?）: `alias $a $b` は core-8（b2e5526）で入った（done.md）
  - `$@` の読み取り専用（`Exception#backtrace` が要る） 要確認（stale?）: `Exception#backtrace` は core-9（fe2846d）で入った。`$@` の読み取り専用は未確認
  - `method_missing` を多用する負荷の時間は未計測（毎回 `send_miss` と `lookup` を通る）
  - `tests/run.rs` は子プロセスを timeout なしで起動する。ハングすると `cargo test` が止まる（core-6 で 17 分止まった）。`timeout` で包むか `wait_timeout` を使う 要確認（stale?）: 子プロセスの 60 秒の timeout は fa-1（e3fcc7b）で入った（done.md）。ファイルは crates/garuby/tests/run.rs
  - garuby に BasicObject のクラスが無いので、既定の `method_missing` は Kernel にある 要確認（stale?）: BasicObject は core-9（fe2846d）で入った（done.md）

- **core-6（2026-11-27、e5b92bc）の残り** `[P1][M]`: core-1〜5 の残りを片付けたときに残したもの（agent の報告と lead の監査）。
  - `method_missing`: `def method_missing` を持つファイルが 61（grep）。core-N の残りに無かった大きな残り 要確認（stale?）: `method_missing` は core-7（752bb52）で済み（done.md）
  - `$@`（`Exception#backtrace` が要る）、`raise` が `cause` を入れること 要確認（stale?）: `Exception#backtrace` は core-9 で入った。`$@` と `raise` の `cause` は未確認
  - ブロック引数の自動展開（`|a, b|` に Array でない値 1 つ）で `to_ary` を呼ぶこと（yield のホットパスなので見送った） 要確認（stale?）: ブロック引数の `to_ary` は core-7（71c0662）で済み（done.md）
  - 演算子の可視性は「レシーバが self と同じ値か」で判定している（`x = self; x + 1` も通る。CRuby は構文で `self` と書いたかを見る）
  - `alias $a $b`（`$;` `$/` `$~` などの特殊なグローバルの表が要る）、`defined?($1)` / `defined?($&)`（Regexp） 要確認（stale?）: `alias $a $b` は core-8（b2e5526）で済み。`defined?($1)` / `defined?($&)` は未確認
  - `$!` はふつうのグローバル変数として持つので、`$! = x` が代入できてしまう（CRuby は読み取り専用）（lead の監査） 要確認（stale?）: `$!` の読み取り専用は core-7（a7945a9）で済み（done.md）
  - `get_constant` が参照のたびに `ancestors` の Vec を作る（gcd で目立つ。core-6 で gcd が −180M になったのはこの経路の判定が 1 つ減ったため） 重複: P3「定数の探索に cache が無い」（先頭ブロックにあった fiber-1 の計測の項目もそこへ統合した）
  - 上流の差: `to_ary` が Array 以外を返したときの TypeError の文面が master は "can't convert X into Array"、4.0.10 は "to Array"（garuby は master に合わせた）
  - rubyharness の `t/hand/` に `syntax_check_warnings_tmp_*.rb` が 4 本残っていて、テストとして拾われている（共有の harness の話。先頭の user 依頼の ENOENT の件と同じ根） 要確認（stale?）: `run_specs.rb` の修正は rubyharness f5d95a2（先頭の user 依頼の項、done.md）。`syntax_check_warnings_tmp_*.rb` が今も集まるかは未確認

- **core-5（2026-11-27、1e98dda）の残り** `[P1][S]`: パターンマッチを入れたときに残したもの（agent の報告）。
  - rescue したときに `$!` が設定されない（`pattern_outer_bind_deconstruct_cache` はこれだけで落ちる。core-3 の残りの「`rescue` 修飾子などが `$!` を設定しない」と同じ） 要確認（stale?）: rescue の `$!` は core-6（3b14721）で済み（done.md）
  - `respond_to?` が `respond_to_missing?` を見ない（`pattern_respond_to_missing_1024`） 要確認（stale?）: `respond_to_missing?` は core-6（758877e）で済み（done.md）
  - `NoMatchingPatternKeyError#key` は key が無いとき nil を返す（CRuby は ArgumentError） 要確認（stale?）: `NoMatchingPatternKeyError#key` は core-6（468bcfc）で済み（done.md）
  - 対象なしの `case/in` は unsupported
  - パターンの要素は deconstruct した Array に `array_element` などで触る（CRuby は `[]` を send。`[]` を再定義した Array の subclass でだけ違う）
  - パターンのファイルの次の止まりどころ（範囲外）: Struct / Data、Float、Regexp、refinements、`Exception#backtrace`、`detailed_message`、`Module.new`、`Class#<` 要確認（stale?）: Struct（oc-3）・Float（fl-1）・Regexp の間に合わせ（re-1）・`Exception#backtrace`（core-9）・`Module.new`（core-8）は入った（done.md）
  - 命令数の測定で、gcd の 1 回が +78M 命令になった。agent の推測は定数の表（std の `HashMap`、プロセスごとに hash の seed が変わる）の衝突で、確かめていない。決まった seed の hasher にすれば命令数の比較が安定するはず

- **core-4（2026-11-27、69be3eb）の残り** `[P1][M]`: `def` の中の `def`・`undef`・可視性・`alias_method`・Proc の中の `yield`・ブロックの中の引数なし `super` を入れたときに残したもの（agent の報告と lead の監査）。
  - 可視性は二項演算子の遅い経路と、builtin からの `Vm::send` では検査しない（CRuby は `+` なども検査する） 要確認（stale?）: 二項演算子の遅い経路の可視性は core-6（5520788）で済み（done.md）。builtin からの `Vm::send` は未確認
  - メソッドの中で引数なしの `private` を呼ぶと、使われない default visibility の項目が残る（害はないが CRuby と違う）
  - protected なメソッドは inline cache に入れない（`self` で答えが変わるため）。呼ぶたびに探索する（lead の監査、未計測）
  - ブロックを持つメソッドの中で Proc / lambda を作るたびに、メソッドのブロックも Proc にして `ProcData::outer` に持つ（`block_to_proc` が再帰で割り当てる）。同じブロックから作るたびに別の Proc になる（CRuby は環境を逃がすのは 1 回）（lead の監査、未計測）
  - 特異クラスを持つオブジェクトのエラー文面が "an instance of X"（CRuby は `#<X:0x…>`）
  - `module_function` と、その区間の `attr_*` は CRuby と一部違う
  - KeywordHashNode の 11 ファイルは `IO.popen([..., err: …])` で、次は Regexp と IO で止まる
  - この辺りのテストの次の止まりどころは範囲外の builtin: `private_instance_methods`、`public_method_defined?`、`instance_method`、`method`、`define_method`、`extend`、`class_eval`、`NoMethodError#name`、`$!` 要確認（stale?）: `define_method`・`instance_method`・`class_eval` は core-9、`extend` は core-8、`private_instance_methods` は core-10、`$!` は core-6 で入った（done.md）
  - why.rb の上位（core-4 の後）: Regexp 393、Float 332、CaseMatchNode 13

- **core-3（2026-11-27、4a845e1）の残り** `[P1][M]`: Splat・分解・クラス変数・補間つき Symbol・`...` を入れたときに残したもの（agent の報告と lead の監査）。
  - メソッドの中で作った Proc の中の `yield` / `g(...)` からメソッドのブロックが見えない（`ProcData` が外側のブロックを持たない。下の P2「外に出た Proc の中の `yield`」と同じ） 要確認（stale?）: Proc の中の `yield` は core-4（bc4bbea）で済み（done.md）
    - 重複: 外に出た Proc の中の `yield`（P2）
  - ブロックの中の引数なし `super`（5 ファイル）。引数なし `super` と、分解する仮引数 / `it` の組み合わせ 要確認（stale?）: ブロックの中の引数なし `super` は core-4（082a2d5）で済み（done.md）
    - 重複: 引数なしの `super` はメソッド本体の中だけ（P2）
  - splat でない `f(**h)` で `h` が空のとき、`{}` を位置引数として渡す（CRuby は何も渡さない。splat の経路だけ直した） 要確認（stale?）: 空の `**h` は core-6（f33b345）で済み（done.md）
  - 多重代入・仮引数の分解の右辺に `to_ary` を呼ばない 要確認（stale?）: `to_array` が `to_ary` を呼ぶのは core-6（bc1c7f9）で済み（done.md）
  - クラス変数の "is overtaken" の RuntimeError が無い 要確認（stale?）: クラス変数の 'is overtaken' は core-6（6c21ba2）で済み（done.md）
  - `rescue` 修飾子などが `$!` を設定しない 要確認（stale?）: `$!` の設定は core-6（3b14721）で済み（done.md）
  - `alias $a $b`（該当 2 ファイルは `$0`、`$;` の別名で、特殊なグローバルの別名の表が要る） 要確認（stale?）: `alias $a $b` は core-8（b2e5526）で済み（done.md）
    - 重複: core-1 の残りの `alias $a $b`
  - `intern` 命令は UTF-8 でないバイト列を置換文字に変えてしまう（`String::from_utf8_lossy`、lead の監査）
  - 多重代入の `*rest` の前後の左辺は各 65,535 個まで（超えるとコンパイラが panic、`pack16`）
  - why.rb の次の上位（core-3 の後）: `def` の中の `def` 15、`undef` 15、CaseMatchNode 13、KeywordHashNode 13 要確認（stale?）: `def` の中の `def`・`undef`・`CaseMatchNode` は core-4 / core-5 で済み（done.md）
    - 重複: `def` の中の `def`（P2）、`extend`、`prepend`、`alias`、`undef`、`private` などの可視性（`undef`）、多重代入、文字列補間、`when *list`、`case ... in`（CaseMatchNode）

- **core-2（2026-11-27、845a1d1）の残り** `[P1][M]`: 引数まわりを入れたときに残したもの（agent の報告）。
  - `super` からのキーワード引数、`f(*a, k: 1)`、ブロックの `**{}`（CRuby は空の Hash を落とす）はまだ正しくない
    - 重複: キーワード引数は Ruby 2 に近い形（P2）
    - 要確認（stale?）: `f(*a, k: 1)` は core-3 の 0bfd225、`super` のキーワードは 9c6a003 で入った（`docs/done.md`）。ブロックの `**{}` は未確認
  - `&:sym` で渡したブロックはキーワード引数を位置引数で渡す
  - 引数の分解（`|a, (b, c)|`、`def f(*a, (b, c))`、MultiTargetNode、25 ファイル）、`...` の転送（ForwardingParameterNode、12 ファイル）、匿名の `*` / `**` 引数
    - 要確認（stale?）: 引数の分解は b6df9eb、`...` の転送は 9c6a003、匿名の `*` / `**` は 0bfd225 で core-3 に入った（`docs/done.md`、`docs/current_goals.md` の「済み」）
  - `def` の中の `def`（12 ファイル。下の P2 の項目と同じ） 要確認（stale?）: `def` の中の `def` は core-4（f3aa320）で済み（done.md）
    - 重複: `def` の中の `def`（P2）
  - `g(&)` は呼ぶたびに Proc を作る
  - `Code::block_level` を u16 にした（`Code` を 128 バイトに保つため）。ブロックの入れ子が 65,536 を超えるとコンパイラが panic する
  - 命令数はベンチ 4 本（fib / while / tak / gcd）だけ測った。ブロック呼び出しと `*rest` を持つメソッドの呼び出しは未計測

- **core-1（2026-11-27、2c286b2）の残り** `[P1][S]`: `&.`・`defined?`・`__FILE__`・`alias` を入れたときに残したもの（agent の報告。ファイル数は `why.tsv` の grep）。
  - `private` / `public`（17 ファイル）と `alias_method`（12 ファイル）。可視性が無いので、private な `m` への `defined?(obj.m)` が "method" になる（CRuby は nil） 要確認（stale?）: `private` / `public` / `alias_method` は core-4（d9d0d48、8b9ab58）で済み（done.md）
    - 重複: `extend`、`prepend`、`alias`、`undef`、`private` などの可視性（P1）
  - `alias $a $b`（2 ファイル）、`__dir__`（約 17 ファイル。CRuby ではメソッド）、`$x += 1`（GlobalVariableOperatorWriteNode、7 ファイル） 要確認（stale?）: `__dir__` は req-1（65669b8）で入り、`alias $a $b` は core-8（b2e5526）で済み（done.md）
    - 重複: core-3 の残りの `alias $a $b`
    - 要確認（stale?）: `$x += 1` は f818ba4（core-3、`$x op= v`）で入った（`docs/done.md`）
  - `defined?(@@x)`、`defined?($1)`、`defined?($&)` は unsupported のまま
  - `String::Comparable`（GetConstantFrom）が Object 経由で見つかる（CRuby は NameError）。`defined?` の側だけ Object を除いている
  - `defined?` と `__FILE__` の String を毎回作る（CRuby の `defined?` は frozen な String を返す）
  - `alias` のシンボルが補間のとき（`alias :"a#{x}" b`）は unsupported
  - `docs/bassan.html` の表に `singleton_class` と `get_constant_from` が無い（core-1 より前から）。見出しの「jissan commit 7a9f37f / 命令 31 種」と、5 章・5b 章・9 章の「まだ無い」の記述（Proc、ヒープ、`raise "msg"`）も古い（2026-11-27 の republish で確認） 要確認（stale?）: `docs/bassan.html` の表と古い記述は doc-1（2d3f149）で直した（先頭の user 依頼の項）
- **STRESS でだけ timeout するテスト** `[P1][M]`: `deep_nested_eq_stack_1124.rb` は通常は ok、`GARUBY_GC_STRESS=1` では 300 秒を超える（core-1 の agent、load 30〜60 のとき）。出力が正しいかは未確認。先頭の「テスト中の異常な待ち」の一部

- **`extend`、`prepend`、`alias`、`undef`、`private` などの可視性** `[P1][M]`: `alias new old` は済み（1afa0f8）。残りは未対応。
  （2026-11-27 に確認: `alias` は `not supported yet: AliasMethodNode`、`undef` は `UndefNode`、`extend` / `private` は
  NoMethodError。`prepend` は Array のものだけ）
  （要確認（stale?）: `alias` は `docs/current_goals.md` の「済み」と `docs/done.md` の core-1（1afa0f8）で済み。上の「`alias` は
  `not supported yet`」の確認は core-1 より前。残りは `undef`・`extend`・`prepend`・可視性。
  重複: 「core-1 の残り」の `private` / `public`・`alias_method`）
- **ブロックの残り** `[P1][M]`: `redo`、引数の分解、省略可能引数・`*rest` を持つブロック、`while` の値付き `break` / `next` が無い。
  `redo`、引数の分解（`|a, (b, c)|`）、省略可能引数・`*rest` を持つブロック、
  配列 1 個の自動展開（Array が要る）、`while` の `break` / `next` に値を付けること。
  （要確認（stale?）: 「配列 1 個の自動展開」は `27f2e2e`「block argument spreading」で入っているはず。
  `|(a, b)|` は MultiTargetNode で未対応 → 20 ファイル）
  （要確認（stale?）: `docs/current_goals.md` の「済み」に「ネストした多重代入・引数の分解」（core-3、b6df9eb）と
  省略可能引数・`*rest` だけのブロックの Array 展開（core-2、67b1a8c）がある。`|(a, b)|` の「未対応」と、
  省略可能引数・`*rest` を持つブロックは済んでいそう。`redo`、`while` の値付き `break` / `next` は未確認）
- **多重代入、文字列補間、`when *list`、`case ... in`（パターンマッチ）** `[P1][M]`: 一部は済みの疑い。
  （要確認（stale?）: 多重代入（`a, b = b, a`、`x, *y = ...`）と文字列補間（`"a#{1+1}b"`）は 2026-11-27 に CRuby master と
  出力が一致した（`27f2e2e`、`compile.rs` の `MultiWriteNode` / `InterpolatedStringNode`）。`*z, w = ...` は
  `targets after *rest` で未対応。`when *list` は `not supported yet: when *list`、`case ... in` は未対応）
  （要確認（stale?）: `*r` の後の左辺は b6df9eb（命令 `array_post`）、`when *list` は 0bfd225（命令 `checkmatch`）で
  core-3 に入った（`docs/done.md`）。残りは `case ... in`（CaseMatchNode、13 ファイル）だけのはず）

### P2

- **`def` の中の `def`** `[P2][S][推定]`: いまはコンパイルエラーにしている（定義先のクラスが静的に決まらない）。
  重複: 「core-2 の残り」「core-3 の残り」の `def` の中の `def` 要確認（stale?）: `def` の中の `def` は core-4（f3aa320）で済み（done.md）
- **外に出た Proc の中の `yield`** `[P2][M][推定]`: `proc { yield }` が LocalJumpError になる（CRuby は呼び出し元メソッドの block を呼ぶ）。
  Proc に作られたメソッドの block を持たせていないので、
  `proc { yield }` を呼ぶと LocalJumpError になる（CRuby はそのメソッドの block を呼ぶ）。
  重複: 「core-3 の残り」の外に出た Proc の中の `yield` 要確認（stale?）: Proc の中の `yield` は core-4（bc4bbea）で済み（done.md）
- **Proc の残り** `[P2][M][推定]`: `define_method`、`instance_exec`、`curry`、`Method` など多数が無い。
  `define_method`、`instance_exec` / `instance_eval`、`curry`、`>>` / `<<`、
  `Method` オブジェクト（`method(:f)`）、`Proc#parameters`、`Proc#==`、
  `proc` に渡したブロックの `return` の
  orphan 判定以外の細部（`break` は常に LocalJumpError）。
  （ブロックの `&b` 引数とキーワード引数、匿名の `&` は上の「メソッド・ブロックの引数の残り」へまとめた。
  2026-11-27 に確認: `define_method` / `parameters` / `method` は NoMethodError） 要確認（stale?）: `define_method`・`instance_exec` は core-9（fe2846d）、`Object#method` / Method は oc-2（74542a6）で入った（done.md）。`curry` / `>>` / `<<` / `Proc#parameters` / `Proc#==` は未確認
- **キーワード引数は Ruby 2 に近い形** `[P2][L][推定]`: `super`・`yield`・`f(*a, k: 1)` のキーワード引数が位置引数の Hash になる。
  呼び出し側の `k: v` は末尾の Hash 引数（Args.kw の印つき）
  で、受ける側は隠れた最後の引数で受けて先頭で分配する。`super` と `yield` からの
  キーワード引数、`f(*a, k: 1)`（splat と併用）は印が付かず、位置引数の Hash になる。
  重複: 「core-2 の残り」の `super` からのキーワード引数・`f(*a, k: 1)`
  （要確認（stale?）: `yield` は e2b941d（core-2）、`f(*a, k: 1)` は 0bfd225、`super` は 9c6a003（core-3）で入った（`docs/done.md`）。
  どれも CRuby と一致するかは未確認）
- **特異クラスの残り** `[P2][M][推定]`: 特異クラスの特異クラス、`singleton_class` などが無い。
  特異クラスの特異クラス（`class << self; class << self`）は
  NotImplementedError。`singleton_class` / `define_singleton_method` /
  `singleton_methods` は未実装。オブジェクトの特異クラスの名前が `#<Class:#<Object>>`
  （CRuby はアドレス付き）。特異クラスを持ったオブジェクトは `class` が変わるので、
  そのオブジェクトへの send の inline cache は外れる（cache は class で引く）。 要確認（stale?）: `singleton_class` / `define_singleton_method` / `singleton_methods` は core-9、特異クラスの特異クラスは core-10（983875e）で入った（done.md）
- **定数の残り** `[P2][M][推定]`: `const_get` 系、`A::B ||= v` などが無い。
  `Module#const_get` / `const_set` / `constants` / `const_defined?`、
  `Module.nesting`、`const_missing`、`autoload`、`A::B ||= v` などの演算代入
  （ConstantPath*WriteNode）、多重代入の `A::B` 先（ConstantPathTargetNode）、
  `private_constant`、定数の再代入の警告、メソッドの中の定数代入を SyntaxError にすること、
  `X = Class.new` で名前が付くこと。 要確認（stale?）: `const_get` は bi-1、`const_set` と `already initialized constant` の警告は core-10、`A::B ||= v` は core-8、ConstantPathTargetNode は oc-2、`X = Class.new` の名前は oc-3 で入った（done.md）
- **引数なしの `super` はメソッド本体の中だけ** `[P2][M][推定]`: ブロックの中では未対応。
  （ブロックの中では未対応）
  重複: 「core-3 の残り」のブロックの中の引数なし `super` 要確認（stale?）: ブロックの中の引数なし `super` は core-4（082a2d5）で済み（done.md）
- **`raise "msg"`、`e.message`、`e.backtrace`** `[P2][M]`: `e.backtrace` が無い。
  String と backtrace が要る。
  （要確認（stale?）: `raise "boom"` と `e.message` は 2026-11-27 に CRuby master と一致した（String は `c879b0d` で
  入っている）。`e.backtrace` は NoMethodError のまま。「例外の表示」の最後の項目と対） 要確認（stale?）: `Exception#backtrace` は core-9（fe2846d）で入った（done.md）
- **ヒープオブジェクトと GC** `[P2][L]`: 残りは Symbol（動的）・Float・Bignum。
  String、Array、Hash、Symbol（動的）、Float、Bignum。
  runtime を saruby（astrust）と共有するかは、astrust 側が precise moving になってから決める。
  （要確認（stale?）: String・Array・Hash は入っている（`c879b0d`、`27f2e2e`、`6bac514`、`crates/garuby/src/heap.rs` /
  `array.rs` / `hash.rs`）。GC も `c28a06e`、`e395e39` で入っている。残るのは Symbol（動的）・Float・Bignum。
  `2**100` は `Bignum is not implemented` の NotImplementedError、`1.0` は FloatNode で未対応）
- **ユーザ定義クラスのインスタンス** `[P2][S]`: 要確認（stale?）。
  ヒープが要る。いまインスタンスを持てるのは
  例外クラスだけ。
  （要確認（stale?）: `c879b0d` でインスタンス変数・`attr_*` を持つオブジェクトがヒープに入り、2026-11-27 に
  `class P; attr_accessor :a; def initialize(a) ...` が CRuby master と一致した）
- **Hash の default proc** `[P2][S]`: 残りは `default_proc=`・`to_proc` など。
  `Hash.new { }` と `[]` は対応。`fetch`・`default_proc=`・
  `to_proc` などは未対応。
  （要確認（stale?）: `fetch` は `crates/garuby/src/hash.rs:287` にある）
- **`p` に複数引数** `[P2][S]`: 要確認（stale?）。
  Array を返すので未対応。
  （要確認（stale?）: `p a, b` は 2026-11-27 に CRuby master と一致した。Array は入っている）
- **Hash のキーに使う String は複製するが freeze しない** `[P2][S][推定]`: （CRuby は freeze する）。
  （2026-11-27 に確認: `String#frozen?` が無い）

### P3

- **gcd の命令数 +0.17 %** `[P3][S]`: core-1 の前後（d43596a → 5d515a7）で gcd だけ残った増加。agent の推測は `slow_op` のコード配置（`Op` の tag が 1 バイト読みになった）で、未確認
- **Float** `[P3][L]`: flonum の値表現は garuby が持つ（runtime を共有しても値の表現は要る）。
  算術以外のメソッドは最小限に。（`docs/current_goals.md` で後回し。coverage.md の 249 ファイル）
- **Regexp** `[P3][L]`: runtime の側。ASTrust を待つ。（coverage.md の 266 ファイル、後回し）
- **Proc#inspect が場所を出さない** `[P3][S][推定]`: CRuby は `#<Proc:0x... file:line (lambda)>`。
- **環境は常にヒープ** `[P3][L]`: 逃げ解析をしてスタックに置く最適化。
  ブロックに捕捉される局所変数を持つスコープは、入口で必ず Env
  オブジェクトを割り当てる（逃げないブロックでも）。逃げ解析をしてスタックに置く最適化は後で。
  局所変数の読み書きは `get_local` / `set_local` で hops 回 parent をたどる。
- **`return` の orphan 判定が線形** `[P3][S][推定]`: `Vm::homes` を後ろから探す。
  `Vm::homes`（走っているメソッド・lambda の serial）を
  後ろから探す。深い再帰の中で外れた Proc の `return` は遅い。 要確認（stale?）: `Vm::homes` はもう無い（`grep homes crates/garuby/src` が 0 件）。home はフレームの `home` serial（crates/garuby/src/vm.rs の `Frame::home`）になった
- **ブロック呼び出しのたびに outer env slot を書く** `[P3][M][推定]`: 捕捉する変数が無いブロックでも 1 store かかる。
  ブロックのフレームは registers の後ろに
  1 slot（作られた環境）を持つ。捕捉する変数が無いブロックでも 1 store かかる。
- **`Vm::blocks` の `break` 判定** `[P3][M][推定]`: block 付き send のたびに push / truncate する。
  block を付けた send のたびに `BlockRef` を push / truncate
  し、戻り値が `break` かを見る。block なしの send には影響しない。
- **特異メソッドを Integer や Symbol に定義すると TypeError** `[P3][S][推定]`: （CRuby と同じ）。
  Float も flonum にしたら同じ扱いにする。
- **定数の探索に cache が無い** `[P3][M]`: `get_constant` のたびに cref の鎖をたどる。
  `get_constant` のたびに cref（字句的なスコープ）の鎖を
  たどり、各クラスの HashMap を引き、見つからなければ ancestors を組み立てて探す。
  CRuby のように定数の serial と inline cache を入れる。
  - 統合（元は先頭ブロック、user 依頼（2026-11-27）の下の項目）: **定数の参照に inline cache が無い**（fiber-1 の計測）: `lookup_const` が毎回 `ancestors` の `Vec` を作る。Fiber の往復の約 11 %（約 170 命令）、core-6 では gcd で目立った。下の「定数の探索に cache が無い」と同じ
- **cref は表に積むだけ** `[P3][S][推定]`: `Vm::crefs` は消さない。
  `Vm::crefs` は (クラス, 外の cref) を重複なしで積み、消さない。
  `class_eval` などで動的に cref を作るようになったら増え続ける。
- **`super` の探索が遅い** `[P3][M][推定]`: inline cache なし。
  呼ぶたびに ancestors を組み立てて探す（inline cache なし）。

## GC（docs/gc.md）

- **builtin の rooting は目で確かめている** `[P2][L]`: 通らない経路の漏れが残りうる。
  割り当て・呼び出しをまたいでヒープ値を Rust の
  変数に持たない。`GARUBY_GC_STRESS=1` と GC 回数の照合で、テストが通る経路だけは検査される。
  通らない経路の漏れは残りうる。
- **フレームのレジスタを毎回 nil で埋める** `[P3][L]`: （design.md 7.2 の案 1）。
  呼び出しのたびに
  `nregs + nenv - nparams` 個の store。性能が問題になったら liveness による root map
  （7.3、案 2）に替える。 重複: 先頭の「次の候補（perf-1 の順位）」の「nil で埋めるのを…レジスタだけにする」
- **外部メモリ（external bytes）を数えていない** `[P3][S][推定]`: Bignum を入れるときに要る。
  ASTro は GMP などの外部割り当ても閾値に
  足す。Bignum を入れるときに要る。

## 例外の表示

- **backtrace は例外が抜けてきたフレームだけ** `[P2][L]`: CRuby は raise の時点のスタック全体で、rescue して別フレームで raise し直すと違う。
  CRuby は raise の時点のスタック全体。
  rescue して変数に入れておき、別のフレームで raise し直すと違いが出る。`e.backtrace` は
  Array / String が要るので未対応。
  （要確認（stale?）: Array / String は入っている。`e.backtrace` 自体は未対応のまま（2026-11-27 に確認）。
  「Ruby の機能」の `e.backtrace` の項目と対） 要確認（stale?）: raise の時点の backtrace は cfs（72135bb）で入り、`Exception#backtrace` は core-9 で入った（done.md）
- **SystemStackError の深さ** `[P3][S][推定]`: garuby は 10,000 段で打ち切る。
  garuby は 10,000 段で打ち切る（CRuby は約 10,900 段、
  ネイティブスタックの大きさで決まる）。control frame stack を入れるときに見直す。 要確認（stale?）: cfs（72135bb）で `MAX_FRAMES` = 10,000 のフレーム数による上限になった（done.md）。CRuby との段数の差の記述は cfs の残りと同じ
- **backtrace の段を例外ごとに String で作る** `[P3][M][推定]`: ラベルの `format!` が例外を制御に使うループで重い。
  例外が handler の無いフレームを抜けるたび、
  ラベル（`Object#foo` など）を `format!` する。例外を制御に使うループでは重い。
  ラベルは（関数, 所有クラス, 名前）のまま持ち、表示するときに作る形にする。
- **`Did you mean?`**（did_you_mean）と error_highlight は出さない `[P3][S][推定]`: テストの期待値は
  `ruby --disable-error_highlight` で作っている。

## 計測

- **sp4 での計測** `[P3][M]`: 例外対応・線形コード・命令追加の版を CRuby と並べて測る。
  例外対応・線形コード・命令追加の版を、sp4 で CRuby と並べて測る。
  これまでの時間は sp3（garuby 同士）と開発機の命令数だけ。 要確認（stale?）: CRuby との sp4 の比較は bench-1（`~/ruby/src/trials/2026-11-28-garuby-vs-cruby-jit/`）で取った（先頭の user 依頼の項）。例外対応・線形コードの版の個別の比較かは未確認
- **ベンチを増やす** `[P3][M]`: fib / tak / loop / gcd の 4 本は全部 Fixnum と呼び出しだけ。
  いまは fib / tak / loop / gcd の 4 本で、全部 Fixnum と呼び出し。
  例外を実際に投げるもの、クラスとメソッド探索が効くもの、ブロック（`times` の中で捕捉変数を
  更新する）を足す。
- **LTO の時間での裏取り** `[P3][S]`: 命令数では 6〜14 % 減。時間では未計測
  （`ideas/measuring/garuby-release-lto.md`）。

## 環境

- **Bash の sandbox が動かない** `[P3][L][推定]`: `apply-seccomp: ... Permission denied`（nested userns の制限）。
  作業はすべて sandbox を外して実行している。
