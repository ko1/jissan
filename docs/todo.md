# TODO

- [ ] **user 依頼（2026-11-30 10:5x JST）** `[P1]`: 「2 は、もうちょっと待とうか」（lead の問い「設計の作業（文字列の `eval` など）を opus で進めてよいか」への返事）。user が言うまで opus の agent は起こさない
- [ ] **user 依頼（2026-11-29 21:4x JST）** `[P1]`: 「おまかせします。sonnet で解決する todo をじゃんじゃか解決しちゃって。」— token の決まり（CLAUDE.md）の範囲で、sonnet でできる `[S]` の項目を順に agent に出す。2026-11-29 に出したもの: stale-1（要確認の印の確認、merge 済み）、range-1（Range のハングと `max(n)`）、misc-1（arity の文面・`print` と `$\`・File の errno）、data-1（`Data.define`）

- bench-1 の残り（user 依頼 2026-11-28「CRuby (yjit, zjit) との比較」は済み → done.md の「user 依頼」）:
  - [ ] `[P3][L][推定]` **fib / tak が 11-26 の版より遅い**（bench-1 が見つけた）: 2026-11-30 の sp4（lead、`~/ruby/src/trials/2026-11-30-garuby-sp4-perf/`、中央値）: 8ae61c8 で fib 0.948・tak 2.947 と 11-28 の版（1.272・3.838）より速くなったが、11-26 の版（0.649・2.021）にはまだ届かない。loop 0.570・gcd 0.537・Optcarrot 16.3 fps は 3 つの版でいちばん速い。どの commit で戻ったかは調べていない。user 2026-11-30「11-26 はインチキしていたのを是正したんだね」: 11-26 の版はブロック・ヒープのオブジェクトと移動する GC・例外の `Result` を持たず、その分は正しさの費用なので 11-26 の数字は目標にしない。削れる見込みがあるのは「やり方が重い」分（nil で埋めるのを全部のレジスタにしている、`check_arity` / `class_of` が関数呼び出し、呼び出しの経路の struct の丸ごとの copy）。それ以前: sp4 の時間で fib 0.652 → 1.245 s、tak 2.014 → 3.820 s（b2bf1f5 の binary と 32b976b の binary、同じ日に同じ機械で）、gcd は 1.166 → 0.754 s と速くなった。lead が開発機で命令数を確かめた: fib 13.69G → 19.32G（+41 %）。~~merge ごとの命令数は前の merge とだけ比べていたので、積み重なった分を見落とした~~（lead の推測、perf-1 で**撤回**: 増えたのは agent の手順の前、2026-11-26〜27 の直接の commit で、1 呼び出し 437 → 705.5 命令の頂点は 1b807a3。agent の merge はどれも ±0 か減らした）。perf-1（`~/ruby/src/trials/2026-11-28-garuby-call-path-regression/`）の結論:
    - 命令数の主な段: 69f1b1b ブロック（+78 / 呼び出し）、c879b0d heap と GC（+50、`class_of` が関数呼び出しに・`Heap::get`）、c28a06e 呼ばれる側のレジスタを毎回 nil で埋める（+37、外す実験で 51 減る）、6c1d403（`class_of` 20）、`check_arity` が関数呼び出し（22）。LTO の効果は小さい（master で 0〜2 %）
    - **時間が延びた原因は別**: 658ca62（`slow_op` を外に出した）は命令数 −7.5 % だが cycles は fib +10 %・gcd +20 %。`slow_op(op: Op, …)` が op を値で受け、毎回スタックに書いて読み直す（store-to-load forward が 1 呼び出し 21.7 → 42.0）。命令数だけ見る検査ではこれが改善に見えた
    - [ ] `[P3][L][推定]` 次の候補（perf-1 の順位）: nil で埋めるのを最初の GC 点より前に読みうるレジスタだけにする（51 / 呼び出し、docs/gc.md の理屈を先に確かめる）、呼び出しの経路の struct の丸ごとの copy（フレームの 48 バイト、cache の 40 バイト）と Send の後の `reload!`、レジスタの読み書きのたびの配列の長さの検査（約 40 / 呼び出し）、dispatch の既定の腕（2 / op）
      - 統合（元は「GC（docs/gc.md）」節の **フレームのレジスタを毎回 nil で埋める** `[P3][L]`、「重複」と印のあった項目。ここへ移した）: （design.md 7.2 の案 1）。呼び出しのたびに `nregs + nenv - nparams` 個の store。性能が問題になったら liveness による root map（7.3、案 2）に替える。
      - 統合（元は「インタプリタ」節の **呼び出しの経路が重くなった** `[P3][L]`、「重複」と印のあった項目。ここへ移した）: 機能を足すたびに、使わない呼び出しも遅くなった（fib で約 100 命令/呼び出し増）。ブロック・省略可能引数・super を足すたびに、それらを使わない呼び出しも遅くなった。fib で 1 呼び出しあたり約 100 命令増（1c3d621 → 658ca62）。`Frame`（5 項目）の値渡し、UNDEF の fill、`class_of`、`slow_op` 経由の呼び出しなどが候補で、内訳は未特定（`~/ruby/src/trials/2026-11-26-garuby-call-path`）。内訳は perf-1（上、`~/ruby/src/trials/2026-11-28-garuby-call-path-regression/`）が出した。
  - [ ] `[P3][M][推定]` bench-1 の残り: garuby に `ENV` が無く ruby-bench の harness が動かない、`loop` ベンチはトップレベルのループで JIT が何もコンパイルしない（JIT と比べるならメソッドの形が要る）、sp4 の CRuby master は 2026-11-25 のまま、YJIT の fps が harness（285–287）と `--benchmark`（299–305）で違う理由は未確認
- 言語の中核の残り（core-10〜23 の残り。親にしていた user 依頼 2026-11-28「nil_p 命令っているの？」は済み → done.md の「user 依頼」）:
  - [ ] `[P1][M][推定]` 要旨: core-10 の細かい不一致と、lead が気づいた性能・安全の穴が残っている。 core-10 の残り: `$stdout` / `$stderr` の「must have write method」（IO が無い。`respond_to_missing?` も見る）、特異クラスの中の定数の警告の名前、モジュールを `class A` で開いたときの TypeError に「previous definition」が付かない、`instance_methods` の順が intern 順、`"a".."c"` の splat は TypeError のまま、clone した object が特異クラスを共有すると `singleton_method_added` の受け手を間違えうる、`cargo test --release` で heap のテストが落ちる（debug だけで通る、master でも）。lead がマージで気づいたもの: `Heap::find_of_class` はヒープの全走査（`singleton_method_added` のときだけ） 確認 2026-11-29: 上の 5 件は done.md へ移した（スニペット a1-a4 が master と同じ出力、`SUPER_SKIP_SHIFT` は vm.rs:144 に const assert、d93f28e）。`$stdout = 1` は garuby が TypeError を出さず未済（CRuby は「$stdout must have write method, Integer given」）。残りの項目は見ていない。
  - [ ] `[P1][M]` 要旨: 例外の cause が、garuby 自身の出す例外・循環・`raise` の引数の一部で CRuby と違う。 core-11 の残り: garuby 自身が出す例外（`rescue` の中の `ZeroDivisionError` など）に cause が付かない（handler で遅れて作るので `$!` が戻っている。コンパイラの `$!` の扱いに触る）、循環した cause（CRuby は `a` の複製を投げる）、3 引数の `raise` と `cause:` 以外のキーワード、捕まえない例外の表示に cause が出るか未比較。cause と set_backtrace の値は `@` の無い隠し ivar（`cause`、`__backtrace__`）に持つ。Hash のキーの String を複製して freeze する件は、garuby に frozen の状態が無い（`freeze` は何もしない）ので見送り
  - [ ] `[P2][S]` 要旨: core-21 で見つけた Range の WCRASH / TIMEOUT と、why.rb の上位に残った大きな builtin の不足。 core-21 の残り: **新しい WCRASH** `range_nmin_stream_1125`（`(1..2**40).min(2)` が `sort` で全要素を作ろうとして約 8 TB の割り当てで abort。前は ArgumentError。`(1..2**40).to_a` も同じ危険）。`max(n)` / `max_by(n)` は同点の順が CRuby と違いうる。起動 +418K 命令（prelude の省略可能引数、+2.4 %）。why.rb の上位で残した大きいもの: String の `eval` 123+31、Rational 84、Bignum 49+12、`refine` 40、`stringio` 36、Encoding 31（+ `force_encoding` 26・`b` 25・`encode` 22）、Regexp の `sub` / `gsub` 39+24、`frozen?` 30（frozen の状態が要る）、`private_constant` 27（`GetConstantFrom` に検査が要る）、Time・Set・Data 確認 2026-11-29: `range_min_super_bt_label_1019` は done.md へ移した。`range_nmin_stream_1125` は rubyharness の t/hand を garuby で走らせて rc=0・2.5 s（abort せず、出力は CRuby と差がある）。ただし `(1..2**40).min(2)` / `.to_a` は約 8 TB の abort の危険があるので走らせていない（未確認のまま残す）。`max(n)` / `max_by(n)` の同点の順は未確認。
  - [ ] `[P2][S]` 要旨: 「wrong number of arguments」の細部が残っている。 core-23 の残り: 「wrong number of arguments」の残り（Struct / Data / Thread の `initialize`。`Hash#default(key)`・`String#downcase(:ascii)`・`Proc#call` は misc-1 で済み → done.md）。（why.rb の次の候補の一覧は古いので 2026-11-30 に lead が消した。Numeric の Comparable・Data・Set・lazy・ブロック付き `Enumerator.new` は入った → done.md）
  - [ ] `[P2][S]` 要旨: struct-1（2026-11-29）の残り。 `Hash#to_h` がブロックを見ない、`Array#dig` が TypeError でなく NoMethodError、`Array#eql?` がユーザの `eql?` を呼ばない、名前の無いクラスの NoMethodError の文面が "an instance of "（空）、keyword_init に Integer のキー（`S.new(0 => 1)`）、`Struct.new("Foo")` を 2 回の警告は未比較。String の `sub` / `gsub`（Regexp）が cov_struct69・`struct_new_name_arg_1117`・`struct_conv_fixes_1017` を止める
  - [ ] `[P2][S]` 要旨: data-1（`Data.define`、2026-11-29）の残りと、Data のテストで見つかった Struct の穴（Struct の分は struct-1 でほぼ済み → done.md）。 Data: frozen の状態が無い（`data_init_super_frozen_1024.rb`）、`instance_variables` が無い（値は ivar `@__v` の Hash）、`Data.respond_to?(:new)` が true・`singleton_methods` が CRuby と違う、`allocate` / `instance_variable_defined?` が無い、`to_h` のブロックの結果を `to_ary` で変換しない（`struct_data_to_h_block_coerce.rb`）、`Class.new(Data)` の `inherited` は未比較、backtrace に `<internal:data>` が出る（`bt_data_1125b.rb` は `String#sub` で先に止まる）。CRuby master は Data に `#deconstruct` があり（4.0.10 には無い）master に合わせた。Struct: ブロック付き `Struct.new`・`SS < Struct; SS.new(:x)`・`Struct[]`・`values_at`・Hash のキーにしたときの `hash` / `eql?`・`deconstruct_keys`（`constant_pattern.rb`・`hash_pattern_deconstruct.rb`）。ほか Data のファイルを止めるもの: `Kernel#Array`、`Marshal`、RationalNode。起動 +8K 命令（stub の登録、+0.05 %）
  - [ ] `[P2][S]` 要旨: misc-1（2026-11-29）の残り。 `"ǆ".capitalize` が "Ǆ"（CRuby は titlecase の "ǅ"、Rust に titlecase の表が無い）、9 つ以外の errno は "unknown error - path" の `SystemCallError`、`SystemCallError.new(整数)` が `Errno::*` を返さない、`$stdout` が nil（`$stdout.print` が NoMethodError、前から）、`make test` が tracked の `why.tsv` を書き換える（`tools/why.rb`）、共有の rubyharness の corpus が `make test` の実行中に変わる（agent 同士で PASS を比べられない）
  - [ ] `[P2][M]` 要旨: backtrace の先頭が CRuby と違う 2 つ（呼び出しの経路に触る）。 lambda の arity エラーの先頭が `Proc#call` の呼んだ行（CRuby は lambda を定義した行の `block in <main>` で `Proc#call` のフレームが無い。`invoke_block` がフレームを積む前に arity を検査する、vm.rs の 2130 行あたり）、捕まえない例外の表示に CRuby の caller / callee の詳細が無い。prelude の Ruby が出す例外の先頭が `<internal:prelude>:NNN:in 'File.binread'`（CRuby は `t.rb:25:in 'IO.binread'`。prelude のフレームを backtrace から隠す）
  - [ ] `[P2][S]` 要旨: range-1（2026-11-29、merge 1e0a811）の残り。 Bignum が無いので `(1..2**64)`・`(1..2**40).sum` が動かない（`range_huge_walk2_1125.rb` は known-hangs に残した。ハングではなくすぐ失敗する）、`minmax_by` が無い（Array・Range・Enumerable）、Float の端の Range（"bad value for range"）・`(..5).max(2.5)`・`step` が `Enumerator::ArithmeticSequence` でない・Float の step、`(1..).min_by(2) { break }` が `to_a` で RangeError（CRuby は `each` を回す）、Enumerable の `min/max(n)` は Array・Range 以外で `to_a` を通る。起動 +1.1 %（17.95M → 18.15M、Enumerable#uniq のブロック版と Hash#min_by(n) の prelude）。lead が `Array#uniq` のブロック版で yield の前に読んだ要素を yield の後に使う所を直した（結果の Array に先に積む）
  - [ ] `[P2][M]` 要旨: refl-1（2026-11-29、merge 71032d0）の残り。 `Module#constants` は定義順（CRuby master は symbol ID の hash 表の順で合わせられない。2 つ以上を sort せずに表示するテストは違う）、`3.times.map { proc {} }` の Proc 同士が `==` で true（env が nil のとき呼び出しごとの識別が無い）、Proc を Hash のキーにすると `dup` で引けない（hash.rs の `key_hash_other` / `key_eql`）、`name` / `receiver` を入れたのは method_missing・定数・`const_get` / `const_set`・`const_source_location` だけ（`instance_method`・可視性の NameError・`NameError.new(..., receiver:)` は無い）。ほかに止まるもの: `NoMethodError#private_call?`、`Symbol#name`、例外の `instance_variables`、引数なしの `Module.constants`（字句の scope が要る）、`Kernel#iterator?`、`autoload`、`lambda(&b)`、`BasicObject.constants` に `:BasicObject` が無い
  - [ ] `[P2][S]` 要旨: syn-2（2026-11-30）の残り。 `Method#to_proc` が prelude の `lambda { |*a, **kw, &b| }` なので `method(:m).to_proc.parameters` が `[[:rest, :a], [:keyrest, :kw], [:block, :b]]`（CRuby は Method のもの、`method_to_proc_parameters.rb`。直すなら Method の entry を持つ Proc か `parameters` の上書き＝呼び出しの経路の設計）、prelude のブロックには `sigs` を持たせていない（起動 +157K 命令のため。`parameters` は `[]`）、ブロックの `source_location` 用の行は 0。t/hand の `parameters` を使う 31 ファイルのうち、通るようになったのは block_anon_rest_post・block_unknown_keyword・block_params_order_1016・define_method_arity_post・define_method_parameters・param_anon_names・struct。次の止まり: `eval`（block_destr_anon_rest_1019）、RationalNode（cov_meth128・cov_fn75・cov_fn101・cov_fn127・cov_branch19・cov_prelude13）、`require 'stringio'`（cov_argc48・cov_argty49）、`Thread.report_on_exception=`（cov_mp89）、`UnboundMethod#source_location`（define_method_symproc_params_1123）、`Hash#slice`（method_to_proc_parameters）、`Enumerator.produce`（enumerator_each_break）、`then` のブロック無し（kernel_misc_compat_1015）、`refine`（refine_vis_1017）、`Method#super_method`（method_owner_and_new）、`String#lines`（cov_fn131）、`|a, |` の後の `,`（block_params_dup_underscore_trailing_comma_1025 は SyntaxError で、CRuby は通す？ 未確認）、define_method のブロックの引数の型変換（cov_defm66: Regexp を Integer に）
  - [ ] `[P2][S]` 要旨: syn-4（2026-11-30）の残り。 次の止まりを t/hand の garuby の最初のエラーで数えた（2532 本）: `eval`（`undefined method 'eval'`、Kernel と Binding の両方、46 本。user が待つと言ったので手を付けていない）、`Proc#binding`（4 本: proc_binding_locals・proc_binding_cref_1023・dm_super_escaped_proc_1019・binding_eval_backref_arity_1019。Proc の block 関数が自分の環境の名前表を持たないので、`binding` を含まないブロックの外側の変数が環境に入っていない。ブロックを作る所ごとに「全部捕まえる」印を付けるか、環境に名前を持たせる＝環境の捕まえ方の設計）、`TOPLEVEL_BINDING`（5 本。トップレベルの全ローカルを常に環境に置く必要）、`Kernel.binding` / `send(:binding)`（def_cref_and_binding の `Kernel.binding`: いまは NotImplementedError。呼び出しの前に環境を渡す仕組みが裸の `binding` だけ）、`Binding#implicit_parameters` / `implicit_parameter_get` / `implicit_parameter_defined?`（binding_implicit_1124b・it_local_binding_1020、2 本。いまの名前表は環境を持つ関数ごとで、ブロックごとの区切りが無い。`it` はローカルでない）、`Module#private_constant`（const_path_nesting）、`require 'etc'`（alias_prepended_warn_1020）、`instance_variables`（symbol_id_zero は binding の所は通り、次の止まりがこれ）、`Proc#>>`（binding_c_caller_1021）。`def m(a, **nil)` を `m(x: 1)` で呼ぶと、必須引数が足りない ArgumentError が先に出る（CRuby は "no keywords accepted"。引数の数の検査は呼び出しの経路にある）。`binding` を持つファイルは `binding` という名前が 1 つでもあれば関数ごとに本体を 1 回余計に走査する（prelude は走査しない）。起動の命令数は +17K（18.152M → 18.169M、`Module.nesting` 約 2.7K、残りは binding の定義とコンパイラの検査）。 lead 2026-11-30: `Kernel#binding` は間に合わせの作り（コンパイラが呼ぶ直前に隠しのグローバル `$#binding_env` / `$#binding_names` に環境と名前を置き、builtin が取る。`binding` を含む関数は局所変数を全部環境に置く）。`Proc#binding`・`TOPLEVEL_BINDING`・`eval` まで入れるなら、環境の捕まえ方の設計（opus）から作り直す
  - [ ] `[P2][S]` 要旨: syn-3（2026-11-30）の残り。 t/hand 全 2529 本（known-hangs 以外）を garuby で走らせた panic は 2 本だけで、どちらも直した（done.md）。直していないもの: `fixnum(..).unwrap()` が array.rs・float.rs などに 77 か所あり、入力が Fixnum の範囲外になりうる所（Bignum が無いので NotImplementedError にすべき）が他にもありうる（t/hand では出ない、`grep -rn 'fixnum(.*).unwrap()' crates/garuby/src` で 1 つずつ確かめる）。子スレッドの panic は main.rs:130 の `unwrap` で二重に panic になる（原因は先頭の panic）
  - [ ] `[P3][S]` 要旨: 例外が handler に着く前に持つ Value（`RubyError` の `jump.value` と、refl-1 の `extra` の receiver）は root でない。 例外は最初の handler でオブジェクトになるので Ruby は走らないが、ENTRY を抜けて Rust の builtin を通る間に、その builtin がエラーの経路で Ruby を呼ぶと古い参照になる（lead の監査 2026-11-29、起きる経路は見つけていない）。builtin のエラーの経路を一覧にして確かめる
  - [ ] `[P2][S]` 要旨: small-1（2026-11-29）の残り。 `NoMethodError#private_call?` は fcall / vcall の印を `send_miss` から `method_missing` まで運ぶ（呼び出しの経路に触る、2 ファイル）、frozen の状態が無いので `!` 版が FrozenError を出さない（`mutator_frozen`・`str_chilled_1124s`・`chilled_warning_position_1021`・`symbol_name_same_object_1121`、`Symbol#name` は毎回新しい String）、`nil <=> x` が無いので `min_by` が ArgumentError でなく NoMethodError、`lstrip`・`Integer#between?`・`UnboundMethod#bind_call`・`take` の `to_int`、`remove_const` して同じ名前を足すと `constants` の順が CRuby と違う、`minmax_by` はブロックを全部呼んでから比べる（CRuby は交互）
  - [ ] `[P2][S]` 要旨: small-2（2026-11-29）の残り。 `Hash#eql?` / `Hash#hash` が Kernel の同一性のまま（`container_eql`）、`nil.to_a` / `nil.to_f` が無い、`Kernel.String(x)` / `Kernel.Integer(x)` の module_function の形が無い、`hash` が Bignum を返すと NotImplementedError、`dig` は `[]` / `at` を `send` で呼ぶ（subclass の再定義が見える。CRuby は内部で読む）、`Class#dup`（`subclasses_weak_1018`・`subclasses_struct_data_dup`）、`IOError` などのクラスが無い（`subclasses_of_builtin_classes`）
  - [ ] `[P2][S]` 要旨: sub-1（2026-11-30）の残り。 `gsub!` / `sub!` のブロックが受け手を書き換えても "string modified" の RuntimeError を出さない（受け手は最初に写す）、引数の `to_str` の暗黙の変換が無い、frozen が無いので FrozenError を出さない、ブロックの形は一致のたびに受け手全体を写した MatchData を作る（O(n·m)）、`$~` が Fiber ごとでフレームごとでない（`backref_*`、re-1 の残りと同じ）、`\g<>`・`(?~)` は間に合わせの Regexp に無い。sub / gsub を越えた 64 本の次の止まりどころ: `String#scan` / `ord` / `encode`、`bind_call`、`Set`、`Time`、`eval`
  - [ ] `[P2][S]` 要旨: set-1（2026-11-30）の残り。 Set の `freeze` / `frozen?` は Set の中だけ（`@__frozen`。一般の frozen が入ったら置き換える）、Set の状態は ivar（`@hash` など）なので `instance_variables` が入ったら隠す仕組みが要る（`set_subclass_bracket.rb`）、`Set#hash` は要素の hash の XOR と大きさ（循環した Set の `hash` / `==` は CRuby と違う、`gem_w17_set_recursive_eq_1028l.rb`）、`set_stale_bucket.rb` の 2 行の差は未調査、`Set.allocate` は無い。Set のファイルを止めているほかのもの: `Class#allocate`、`Array.[]` / `Hash.[]` の特異メソッド、`Array#<=>`、`Array#lazy`、`String#frozen?`、`Kernel#instance_variables`、`Hash#rehash`、Range の `==` にユーザの要素（`set_range_eq_user_elements.rb`）
  - [ ] `[P2][S]` 要旨: cmp-1（2026-11-30）の残り。 `[1, nil].min` は `x <=> m` の順で比べて "NilClass with 1"（CRuby は "Integer with nil"）、`Enumerable#minmax` の nil も同じ（CRuby の pairwise は prelude で +620K なので見送り、Rust なら安い）、`clamp` に Range でない引数 1 つで NoMethodError（CRuby は TypeError）と排他的な Range を拒まない、sort のブロックが Integer でも nil でもない値を返したときの文面、`Integer#upto` の Integer でない上限の文面
  - [ ] `[P2][S]` 要旨: lazy-1（2026-11-30）の残り。 `Lazy#to_enum` / `enum_for` が Lazy でない Enumerator を返す（`lazy_to_enum_*`）、`next_values` / `peek_values`・`each(*args)` の受け渡し・`tap_each`・`eager.size`・`grep` の `$~`、`Enumerator::Lazy` の定数は最初の `lazy` の後にしか無い（先に `Enumerator::Lazy` と書くと NameError）、`Lazy#each { }` の戻り値、`"a".."c"` の `to_a`（`lazy_zip_1018`）
  - [ ] `[P2][S]` 要旨: enum-1（2026-11-30）の残り。 ブロック付き `Enumerator.new` で止まっていた 14 本のうち 12 本の次の止まりどころ: `Enumerator#lazy`（lazy-1 で入った → done.md。`lazy_generator`・`lazy_with_index_generator`・`enumerator_subclass_new`・`enumerator_each_break`）と `Enumerator.produce`、`Array#chain` / `Enumerator#+`（`enum_yielder_chain_1018`・`enumerator_1124c`）、`with_object`（`enumerator_multi_yield`）、`StopIteration#result`（`enum_stop_cause_1121`）、`Thread#value`（`fiber_pool_reuse_1122`・`fiber_switch_fpctl_1120`）、TracePoint、`Enumerator#dup` が繰り返しの状態を共有（`enumerator_dup_state`）。前からの制限: `y.yield(4, 5)` の後の `map { |x| }` が `[4, 5]`（CRuby は 4、すべての Enumerator で同じ）
  - [ ] `[P2][S]` 要旨: small-4（2026-11-30）の残り。 `Object#<=>` は lead が足した（done.md）。その 5 本のうち残る 2 本: `enumerable_min_max_running`（prelude の `Enumerable#min` が `<=>` の nil を扱わず `undefined method '<' for nil`）、`sort_classes_spaceship`（Class 同士の比較の文面が "comparison of Class with Module failed"、CRuby は "comparison of Class with Class failed: comparator returned nil"）。ほか: `Hash.[]` が `to_hash` を試さない（CRuby の文面は未比較）、`Class.allocate` / `Module.allocate` / `Range.allocate` / `Regexp.allocate` / `Fiber.allocate` は NotImplementedError（CRuby は作れる。引数なしで中身を作れない）、`Struct.allocate` / `Set.allocate` は中身の無いオブジェクト、`String#frozen?`。ほかの止まりどころ: `between?`、`Integer#&`、prelude の `Enumerable#to_a`、`super_method`、`Thread.current`
  - [ ] `[P3][S]` 要旨: small-3（2026-11-30）の残り。 `scan` / `ord` は無いが、最初に止まるファイルは 0 本（大きな止まりどころが外れたら数え直す。`grep` / `grep_v` / `String#lines` / `each_line` / `Array.new(array)` は fix-2 で済み → done.md）。`Kernel.instance_method(:frozen?)` が NameError。いまの why.rb の上位: fileutils の `module_eval` の String 97、RationalNode 96、`socket.so` 26、`date_core` 26、`ripper.so` 18、Fixnum でない Integer のリテラル 17
  - [ ] `[P3][S]` 要旨: NoMemoryError が無い。 `"a" * 2**61` は CRuby が NoMemoryError、garuby は "string size too big" の ArgumentError（`Array.new` / `Array#*` の "array size too big" と同じ決まり、array.rs 55 行目）。非 UTF-8 のソースの名前は "not supported yet"（source encoding を持たない）
  - [ ] `[P3][M]` 2026-11-30 の merge の後（lead、720ec96 → syn-4）: 18.13M → 18.17M（+0.2 %。syn-3 の既定値の走査 +5K、syn-4 の `Module.nesting`・`binding`・`**nil` +17K）。 要旨: 起動の命令数が 1 日で +2.9 % 増えた（small-2 で一部戻って、日の終わりは 18.13M = +1.7 %）（17.83M → 18.35M、2026-11-29 の 8 つの merge）。 prelude の 1 メソッドで数十 K〜170K 増える（`minmax_by` 7 行で +168K、Errno の 1 行のクラスで 35K）。上の「prelude を毎回 parse・compile する」の項と同じ根。builtin を足すときは Rust で書くか、Data / Struct のように初めて使うときに読む
  - [ ] `[P3][S]` 要旨: `cargo test --release` は関門に入っていない。 2026-11-29 lead が data-1 のマージで `--release` を回したら、heap の単体テストが debug でだけ起きる panic を確かめていて落ちた（`cfg!(debug_assertions)` で囲んで直した）。debug の `cargo test` だけを関門にするか、release も回すかは決めていない
  - [ ] `[P2][M]` 2026-11-30 14:2x JST の集計（lead、c523865 で `tools/why.rb`、2548 ファイル、ok 660）: コンパイラだけで済む止まりは `END { }` 2（`at_exit` が要る）・`__ENCODING__` 2（Encoding が要る）・「unexpected write target」3（CRuby でも構文エラー）だけ。残りの構文の止まりは値の型が要る: RationalNode 149、Fixnum でない Integer のリテラル 20、XStringNode 13 + 3、MatchWriteNode 7、ImaginaryNode 5。 要旨: 構文だけで止まるファイルが残っている（2026-11-30 の syn-1 の後。2527 ファイル）。 コンパイラだけで済むもの: SourceEncodingNode（`__ENCODING__`）2、`END { }`（PostExecutionNode）2。`END` は `at_exit` が garuby に無い（`grep at_exit crates` が 0 件。`exit` も無い）ので、at-exit の proc の置き場（GC の根）と、`run_main` の終わりに逆順で呼ぶ仕組みが要る。これは runtime で、syn-1 は触らなかった。値の型か仕組みが要るもの: RationalNode 141（Rational）、Fixnum でない Integer のリテラル 20（Bignum）、XStringNode と InterpolatedXStringNode 15（プロセスと IO）、ImaginaryNode 6（Complex）、MatchWriteNode 7（本物の Regexp）。ほかの大きな止まりどころ: String の `eval` / `instance_eval` / `class_eval` / `module_eval`（下の項）、実行時の Bignum、ブロック付き `Enumerator.new`
  - [ ] `[P2][S]` 要旨: fix-2（2026-11-30）の残り。 **集計**（fix-2 が 8613510 の garuby で t/hand の 2544 ファイル〔`known-hangs.list` を除く〕を 1 本ずつ走らせ、stderr の最初のエラー行を数えた。エラー行なし 663）。上位 25: RationalNode 149、`module_eval` / `class_eval` / `instance_eval` の String 138（+ main の `eval` 35）、`Integer#**` が Bignum 61、`require 'stringio'` 44、`$stdout.sync=` が nil に（`$stderr` / `STDOUT` が無い）42、`Encoding` 33、`String#b` 31、`String#force_encoding` 30、`require 'socket.so'` 27、`require 'date_core'` 27、`String#encode` 24、`Time` 23、Fixnum でない Integer リテラル 21、`IO.pipe` 20、`String#frozen?` 20（Array 6・その他 11 を足すと 37。`freeze` が no-op で凍結の状態が無い）、`Kernel#dup` of Class / Module 19、`require 'ripper.so'` 18、`TracePoint` 17、`Dir` 16、`Unknown Ruby: garuby`（`RbConfig` / `ruby -e` を起こす系）16、`IO.popen` 15、`require 'bigdecimal'` 15、`Module#refine` 14、`private_constant` 14（json / timeout / pp の require）、XStringNode 14、`String#encoding` 13、`Marshal` 13、`require 'zlib'` 13、`String#[]` の Regexp 13、`ENV` 12、`RbConfig` 11（`Thread#value` 11・`Complex` 11・`String#lines` 11・`Queue` 10・`File#write` 10 が続く）。 直した後（同じ手順、2550 ファイル）はエラー行なし 715（+52。`String#b` の 31 本は 0 になり、次の `force_encoding` 36 / `encode` 34 / `sync=` 46 に移った）。t/hand の `run_specs.rb`（2802 ファイル）は PASS 26744 → 29000、CRASH / WCRASH 0 のまま。 **直したもの**（done.md）: `to_int` による整数引数の変換（Array の `at` / `fetch` / `first` / `last` / `insert` / `rotate` / `rotate!` / `flatten` / `slice!` / `delete_at`、String の `[]` / `slice` / `ljust` / `rjust` / `center` / `to_i`、`Array#fetch` のブロック、`Array#insert` の IndexError）、`Kernel#__method__`、`Kernel#catch` / `throw`（`catch.rb`、最初の呼び出しで読む）（lead 2026-11-30: マージの前に revert した。`throw` を例外 `UncaughtThrowError::Signal` で運ぶので、`catch` と `throw` の間の `rescue Exception` が捕まえてしまう: `catch(:x) { begin; throw :x, 1; rescue Exception; end; 2 }` が CRuby は 1、これは 2。本物は例外でない非局所脱出が要る = VM と呼び出しの経路の作業、todo の fix-2 の項）、`String#lines` / `each_line` / `chars` / `each_char` / `replace` / `b`（`b` は Encoding が無いので複製）、`Array#rindex`（`offset:` なし）、`Enumerable#grep` / `grep_v`、`Array.new(array)`（`to_ary` も）と `Array.new` の引数の数、`Kernel#Array`、`Hash#shift`、`Kernel#instance_variables` / `instance_variable_defined?`。起動: prelude の `collect` / `filter` / `detect` / `Hash#filter` を `map` / `select` / `find` への委譲にして −250K。基準（fix-2 開始時の 8613510 をこの機械で測った値）17,997,128 に対する測定値（`perf stat -r 5`、EMPTY.rb = `nil`）: to_int の変更 +0.7K、`__method__` / `catch` / `throw` の Kernel の定義 3 つで +6.2K（1 つ約 2K）、prelude の委譲 −251K（この時点 17,752,822）、`strings.rs` の 6 メソッド + `rindex` + prelude の `grep` / `grep_v` で +237K（17,990,138。prelude の `grep` 2 行ぶんが大半と見ているが、切り分けていない）、`Array.new` / `Array()` ほか +0.03K、`Hash#shift` / `instance_variables` / `instance_variable_defined?` +3.3K。最終 17,993,500（−3.6K）。 **残り（次の止まり）**: (a) `Kernel#__callee__`（`method_name`・`callee_renamed`・`callee_weakmap_fullmsg_1123c`）— frame は定義時の名前しか持たず、alias で呼んだ名前が要る（呼び出しの経路）。 (b) `String#%` / `format` の `to_int`（`format_numeric_coerce`）— `int_operand` が `&Vm` でフォーマット途中に Ruby を呼べない。 (c) `frozen?` / 凍結（上の 37 本）は heap の header に凍結の bit が要る設計の作業。 (d) `Array#flatten` が `to_ary` を見ない（`array_flatten_to_ary_depth`）。`Hash#fetch` の引数の数、`Array#first(Object.new)` のメッセージ。 (e) `Array#find_index` / `index` / `rindex` の `offset:`（`ary_index_offset_1124`）。 (f) `Hash#select!` / `transform_values!` / `rehash` / `value?`（`hash_compat_1018`・`hash_hints_after_compact`・`hash_objkey_index_1021`・`equal_identity_and_to_hash`）、`remove_instance_variable`（`ivar_nil_defined_remove`・`ivar_set_transition_cache`）、`Kernel#srand`（6、Random が要る）、`Proc#curry`（6）、`Module#class_variables`（5）、`String#each_char` の `chomp`、`Range` の String の begin（`"a".."e"`、8 本。`String#succ` が無い）、`Thread.current` / `Thread#value`。 (g) `catch.rb` の tag の栈は fiber を分けない（Fiber の中で `throw` が外の `catch` に届く）。 (h) `String#lines` は `$/` と paragraph mode（`""`）を見ない。 (i) `String#chars` / `each_char` は UTF-8 前提（`force_encoding` の無い間は同じ）。 (j) `Kernel#instance_variables` は Struct のメンバー（`@a` で持つ）も返す（CRuby は `[]`、`struct_instance_variables`）。 `Kernel#catch` / `throw` は無い（fix-2 の catch.rb は例外で運ぶため `rescue Exception` に捕まり、lead が revert した。例外でない非局所脱出として VM に入れる。6 本が止まる、`catch_throw`・`ensure_paths_1109` ほか）。prelude の `collect` / `filter` / `detect` / `Hash#filter` は `map` / `select` / `find` に委譲した（起動 −251K）ので、ユーザが `map` だけを上書きすると `collect` も変わる（CRuby は別の実体）
  - [ ] `[P2][S]` 要旨: fix-3（2026-11-30）の残り。 **止まりの数**（fix-3 が fix-2 と同じ手順で t/hand の `known-hangs.list` 以外 2561 本を 1 本ずつ走らせた最初の stderr 行）: `$stdout.sync=` が nil に 47、`Kernel#dup` of Class 19、`private_constant` 29（json 14・timeout 3・pp 3 ほか）。 **抜けたもの**: `sync=` の 47 本のうち 7 本は最後まで走り、残りの次の止まり: `String#chomp` 11・`require 'stringio'` 3・`Integer#**` の Bignum 3・`ENV` 4・String の `eval` 3・`String#encode` 2・`String#scrub` 2・`IO.pipe` 2・`Enumerator#with_object` / `Enumerable#chunk_while` / `Encoding` / `zlib` / `Time` / `Thread.report_on_exception=` / `Process.pid` / `Kernel#eval` 各 1。`dup` の 19 本のうち 6 本が最後まで走り、`delegate.rb` の `ruby2_keywords` 7（`Module#ruby2_keywords` が無い）・`Kernel#clone(freeze:)` 1（clone が dup と同じ引数 0 の builtin）・`Module#class_variable_set` 2・`Random` 1・`String#each_line` の引数 1 など。`private_constant` の 29 本のうち 6 本が最後まで走り、`json/ext/parser` 14（C 拡張）・timeout.rb の `ConditionVariable` 3・pp.rb の `UnboundMethod#source_location` 3・`Module#deprecate_constant` 2・`const_missing` 1（garuby は `const_missing` を呼ばない。`private_constant_const_missing.rb`）。 t/hand の `run_specs.rb`（Makefile と同じ引数）: PASS 28878 → 30138、CRASH / WCRASH / TIMEO 0 のまま（master の版と並べて、ツリーが走る間に変わるので件数は近似）。 **残り**: (a) `IO` は `$stdout` / `$stderr` だけ。`$stdin` / `STDIN` / `IO.pipe` / `IO#reopen` / `close` / `external_encoding` / `dup`（t/hand の `$stdout.reopen` 5・`$stdout.dup` 4 ほか）、`Kernel#puts` は `$stdout` を通らない（`$stdout = StringIO.new` で捕まえられない）、`$stdout = x` の `write` を持つ検査が無い。 (b) 起動の命令数: 17.993M → 18.003M（+10K。1 つ増やすごとに約 1.2K）で、fix-3 の予算ぎりぎり。IO のメソッドが増えても最初の呼び出しで定義するので起動は増えない。 (c) `Module#public_constant` は最初の `private_constant` まで無い（その前の呼び出しは NoMethodError）、`private_constant` の `const_get` / `const_defined?` / `Module#constants(false)` 以外の経路（`Object.const_source_location` など）は見ていない。 (d) `Class#dup` で、メソッドの持ち主は付け替えるが、`Func` の cref（定数・クラス変数の字句スコープ）は元のクラスのまま（CRuby も）。`clone` の `freeze:` / 特異メソッド・frozen の引き継ぎは無い（`Kernel#clone` が `dup` と同じ）。 (e) Vm に `Vec` / `HashSet` のフィールドを足すと起動が約 9K 増える（原因は未調査。`u8` なら増えない）。private の名前を `ConstTable` に置いて避けた。
  - [ ] `[P2][S]` 要旨: fix-1（2026-11-30）の残り。 (1) prelude 1 行が起動で 40〜70K かかる理由（callgrind、空スクリプト 18.3M 命令）: コンパイラの異常ではなく、prelude のソース 1 バイトあたり約 760 命令の線形の費用。prelude（18,266 バイト・887 行）は起動のたびに prism で parse して Rust の AST に読み直し（`prism::parse` 約 5.5M。`pm_parse` + `pm_serialize_parse` と `Reader`）→ `Compiler::function` で全メソッドを eager に compile（`compile_unit` 約 8.3M）される。起動 18.3M の約 13.9M がこの経路で、13.9M ÷ 18.3KB ≈ 760 命令/バイト。呼び出し 1 つと引数で 25〜100 バイトなので 20〜75K になる（find_index のブロック 2 つの分岐は約 110 バイトで +71K）。実行されなくても compile される。つまり prelude に 1 行足す費用は、バイト数と式の数にほぼ比例する。直し方: 足す代わりに同じ prelude の重複を縮める。fix-1 は `Enumerable#inject`（同じ each ブロックが 3 つ）を 1 つにして `reduce` を `&b` で委譲にし、約 −260K 命令。その分で take / drop / each_slice / each_cons の変換と find_index の Enumerator を入れて、master（18,168,762）に対して −167K。今後の prelude の追加も、ほかの重複（`collect` / `map`、`detect` / `find`、`filter` / `select`、`count` の 3 分岐など）を縮めて相殺できる。コンパイラに触る案（メソッドの compile を最初の呼び出しまで遅らせる）は lead の判断（起動の約 75 %）。 (2) 止まりを抜けたファイル: array_drop_to_int・enumerable_drop_take・enumerable_n_coerce・enumerable_no_block_enum・hash_merge_to_hash・hash_doublesplat_to_hash は CRuby と同じ出力。次の止まり: ary_index_offset_1124 → `Array#find_index` / `index` / `rindex` の `offset:`（`rindex` 自体が無い。Feature #17056）、gsub_replacement_encoding → `String#encoding`、io_buffer_dump_1123b → `String#b`（その先は IO::Buffer）、kwsplat_misc_1019 → 出力に差（line 19 から `ArgumentError`、Proc を返す部分）。 (3) `Integer#chr` は引数なし（0..255 の 1 バイト）だけ。Encoding の引数・256 以上の UTF-8 は Encoding が要る。 (4) `__conv`（`__to_int` と `__to_hash` を 1 つにした Kernel の隠し private。Kernel のメソッド 1 つも起動に約 2K かかる）は Fixnum / Float / `to_int` だけ（Bignum なし）。`Hash#update` が `{**nil}` を通すか未確認。
  - [ ] `[P2][S]` 要旨: syn-1（2026-11-30）の残り。 止まりを抜けたファイルと次の止まり: cov_mixed9_1128 → ok、flipflop_per_invocation_1125 → String の `eval`（出力に差）、flipflop_thread_1125 → `Thread.pass` / `Thread#value`、parse_warn_misc_1015 → `require 'stringio'`、lang_misc_1124l → XStringNode（バッククォート）、cov_syntax7_1128 → RationalNode。 残り: (1) `END { }`（end_block_nested_1016、ractor_isolation_end_1022）: `at_exit` と終了時の逆順実行が要る（runtime、GC の根の設計を伴う）。 (2) 「unexpected write target」3 本（re_error_desc_1121、ripper_heredoc_dedent_1023、set_trace_func_1023）は直すものが無い: CRuby master も同じ行で SyntaxError（`p(x), y.source` のような代入先でない式の並び）。rubyharness 側のテストが元から構文エラーのファイルで、`why.rb` の「止まり」に数えない。 (3) 正規表現リテラルの条件（`if /re/` が `$_` と照合、フリップフロップの端も）は未対応（本物の Regexp が要る）
  - [ ] `[P2][L][推定]` 要旨: fileutils を使う 14 本の次の壁は String の `eval`。 **fileutils の次は String の `eval`**（14 本）。コンパイラと VM に触る大きな作業なので、token の決まりの間は止める
  - [ ] `[P2][S]` 要旨: backtrace_locations まわりで、残りの 6 本の最初の差が backtrace そのものにある。 core-17 の残り: `base_label` は label の文字列から作る。残りの 6 本の最初の差は backtrace そのもの: `refine` が無い、`Hash#[]` のフレームが余計（default proc）、FrozenError を出さない、`public_send` のフレーム、`send` のフレームが `Kernel#send` と出る（CRuby は呼ばれた先） 確認 2026-11-29: `set_backtrace` に Location の Array は done.md へ移した。残りの 6 本の最初の差は走らせていない（未確認）。
  - [ ] `[P2][S]` 要旨: `StringIO` が無い。 core-15 の残り（起動の費用の件は core-16 で済み。`print` と `$\` は misc-1 で済み → done.md）: `StringIO` が無い。 確認 2026-11-29: `Method#parameters` は a10 で master と同じ。`Warning.__cat_warn` は crates に無い（grep 0 件、3a74cd3 で `Warning.warn` の arity を見る形へ）。起動の費用は core-16（merge d5c6bfe）で戻ったと done.md にあるが命令数は再測定していない（読んだだけ）。`print` が `$\` を見ない（`$\ = "X\n"; print "a"` が CRuby は "aX"、garuby は "a"）、`StringIO`（LoadError）は未済（2026-11-30 lead: 03b72e0 で NameError のまま）。
  - [ ] `[P3][S]` 要旨: `blk_ord` の文面の読み順などの小さな不一致が残っている。 core-22 の残り: `blk_ord` の「comparator returned nil」の文面は block を呼ぶ前に読んだ値で作る（GC で動いていれば名前を間違えうる、lead の監査）、`Module#set_temporary_name`、`(..5).max(2)` は TypeError（CRuby は `[5, 4]`）、Float の Range 確認 2026-11-29: `Numeric` は done.md へ移した。`(..5).max(2)` は garuby が TypeError「can't iterate from nil」で未済（CRuby は `[5, 4]`、c5）。

- **user 依頼（2026-11-27）** `[P1][L]`: 「builtin を増やさない方針の見直し 以外を全部やって」— lead の候補 3 つのうち、control frame stack と JIT なしで Optcarrot の 2 つ。`docs/current_goals.md` に順序と builtin の扱い（lead の解釈）を書いた
  - [ ] `[P1][M][推定]` 要旨: core-8 の細かい不一致と、eval scope の漏れ・Proc の `break` 判定の穴が残っている。 core-8 の残り: `for *a in c`（左右が空、1 ファイル）、`Class.new` の `inherited` hook と Module の子クラスの `.new`、ブロックの中のクラス変数（CRuby と未比較）、特別なグローバル変数の型検査のうち `$stdout = 1` の TypeError、別名があると `set_global_checked`（crates/garuby/src/vm.rs:1790、2026-11-30）が毎回空かを見る、定数の `shareable_constant_value` で freeze しない、Proc の `break` の生存の判定が block の 5 つの値の比較（同じメソッドのフレームで同じリテラルの後の呼び出しに break しうる、CRuby は LocalJumpError、未検査）、`break from proc-closure` の backtrace に `Proc#call` の行が余計。lead がマージで気づいたもの: `eval_scopes` / `eval_index` / `crefs` が（クラス, 外のスコープ）ごとに伸び続ける（`Class.new { }` をループで回すと漏れる）、`__alias_global` に Symbol でないものを渡すと `unreachable!()` で panic（`send(:__alias_global, 1, 2)`）。`slow_op` が小さな変更に敏感（DefineMethod の分岐で fib +200M など、agent が 3 つ避けた。commit message に記録）。**core-9 で済み**: `for *a in c`、`inherited` / `extended` hook と `prepend`、`__alias_global` の panic（TypeError に） 確認 2026-11-29: `extended` hook と `prepend`・`$/ = 3` の TypeError・`global_variables`・`English`・`already initialized constant` の警告は done.md へ移した。`$stdout = 1` は未済（a6）。`set_global` は `set_global_checked` に名前が変わっている（`#[cold]`、alias と special の表を引く。毎回かは経路を読んでいない）。
  - [ ] `[P1][M][推定]` 要旨: bmethod・特異クラス・prepend まわりの細部と String の `eval` 系が残っている。 core-9 の残り: bmethod の `Method#inspect` に引数と場所が無い、bmethod の中のブロックの label が `block (2 levels) in A#m`（CRuby は `<class:A>`）、`bmethods` と eval scope を解放しない（クラス自体も解放しないので一緒に）、`singleton_methods` の順が intern 順（CRuby はメソッド表の順）、prepend したモジュールが include したものを展開しない（`include` と同じ欠け）、`Exception#backtrace` は毎回新しい Array・3 引数の `raise` が無い、String の `class_eval` / `instance_eval` は `eval` が要る（85 の fileutils は `private_instance_methods` と String の `module_eval` で止まる）、`String#sub` が無い、照合先なしでビルドすると `RUBY_VERSION` など 4 つが未定義（sp4 で確かめる）、`tools/why.rb` が `file:N:in '…':` を落とさず同じ理由が分かれる（req-1 の残りと同じ）。agent の数え方で ok から落ちた 3 ファイル（`cvar_toplevel_block_1028`、`instance_eval_str_cvar_1120` / `_nested_1121`）は String の `instance_eval` の NotImplementedError が bare `rescue` で拾われないため（もとから出力は違っていた） 確認 2026-11-29: `method_added` hook・特異クラスの特異クラス・`Symbol#<=>`・`BasicObject#__id__`・`set_backtrace` / `backtrace_locations` は done.md へ移した（a1, a5, a11, a12, a14）。3 引数の `raise`（NotImplementedError「raise with a backtrace」、d11）は未済（`String#sub` は sub-1 で入った → done.md）。
  - [ ] `[P2][M][推定]` 要旨: control frame stack で入れ子の `run` が残る経路と、Rust の再帰の深さの検査が無い。 control frame stack の残り（済みの部分は done.md の「user 依頼」の cfs、merge 72135bb）: クラス本体・`binary`・`ToS`・`checkmatch`・`method_missing`・`call_proc` はまだ入れ子の `run`、Rust だけの再帰（`flatten`、入れ子の Array の `inspect`）に深さの検査が無い、`default_visibility` / `missing_reason` を Fiber ごとにするかは Fiber の段で、prelude のメソッドの段の backtrace を CRuby の `<internal:...>` と比べていない、SystemStackError の段数の表示が CRuby と違う
  - [ ] `[P2][L][推定]` 要旨: 終わっていない Fiber を回収しない・`Fiber#kill` などが無い・unsafe の決まりの検査が未了。 Fiber の残り（済みの部分は done.md の「user 依頼」の fiber-1、merge 39f4ad9）: 終わっていない Fiber を参照が無くなっても回収しない（表が root、`run_main` の終わりまで残る）、`Fiber#kill`・`Fiber[]` / storage・`blocking:`・scheduler・`#inspect`、`docs/unsafe.md` 2.1 の検査していない決まり 5 つ、Miri は流せない（naked asm）、x86-64 Linux だけ
  - [ ] `[P2][M][推定]` 要旨: 再帰した構造の guard の thread-local を Fiber ごとにし、残りのテストを直したい。 再帰した構造（rec-1、2026-11-27）: `inspect` / `join` / `flatten` / `==` / `eql?` / `hash` / `puts` に CRuby の `rb_exec_recursive` と同じ guard。たどり中の表は `builtins.rs` の thread-local（object の id で持つ、LIFO の `Vec`）。**Fiber の段で Fiber ごとの文脈に移すこと**（Fiber の切り替えで LIFO が崩れる）。残り: `recursive_hash_eq_1122b.rb`（Struct）、`recursive_and_lazy.rb`（`Array#<=>` / `Object#<=>`）、`array_1124c.rb` は止まらなくなったが Encoding と `to_str` / `to_ary` の coerce が無く DIFF、`Hash#hash` は id のまま（内容でない）
  - [ ] `[P2][L][推定]` 要旨: 間に合わせの Regexp に機能と性能の穴が多い（ASTrust の Regexp が来るまで最小限）。 re-1 の残り（間に合わせなので ASTrust の Regexp が来るまで最小限）: `$~` が Fiber ごとでメソッドのフレームごとでない（呼んだメソッドの match が呼び出し側の `$~` を上書きする。フレームごとにすると呼び出しの経路に触る）、`sub` / `gsub` / `scan` / `split(/re/)`、`MatchData#values_at` / `regexp`、`$~ =`、リテラルは評価のたびに Regexp を作る、`Regexp.new` の再定義がリテラルに効く、後読み・atomic・`\p{}`・`\k<n>` は NotImplementedError、matcher の 2 億 step の上限（超えると RegexpError）、`(a*)*b` のような入れ子の量指定は指数的、コンパイル済みの表（thread-local の cache）が無制限に伸びる（式展開した Regexp を作り続けると漏れる）。`docs/optcarrot.md` の #2・#4・#7 の記述は古い
  - [ ] `[P2][M][推定]` 要旨: Struct と名前の無いクラスの名前まわりの不一致、`-r` の一覧の置き場所。 oc-3 の残り: 名前の無いクラスの名前は `name` / `to_s` / `inspect` で定数を探して付ける（定数の代入では付けない。`SetConstant` で付けると fib +1.5 %）ので、`class_name` を直接使うエラーの文面などには空の名前が出うる。同じクラスを 2 つの定数に入れたときにどちらの名前になるかは HashMap の順。`Struct.constants` に内部の `__Loaded` が見える、メンバーの値が `@a` の ivar（`instance_variables` に出る）、`Struct.new("Name")` とブロック、`hash` / `eql?` / `to_h` / `dup`、再帰した `inspect`。`-r` の一覧は thread-local（`Vm` に置くと fib +1.35 %、理由は未確認）。Optcarrot の `--opt` は `File.read` で止まる
  - [ ] `[P2][M][推定]` 要旨: `load` の単位の漏れと `require` まわりの未確認・環境依存が残っている。 req-1 の残り: `load` をループで回すと単位が漏れる（`Rc` にして GC で外すのは docs/require.md 8.2）、`LoadError#path`、`load` の `wrap`、`Rc` の版で while が +11 % の理由と leak の版で減った理由（未確認）、Optcarrot を GC stress で（`-f 1` でも 10 分を超えた）、symlink・別の Fiber から同時に require・`$LOADED_FEATURES` を Ruby から書き換えたとき。捕まえない例外の複数行のメッセージで `(Class)` の位置が CRuby と違う（もともと）。`why.rb` の正規化が `file:N:in '…':` に合わず `undefined method require` が別々に数えられる（`tools/`）。`build.rs` がビルド時に照合先の ruby（`~/ruby/install/master/bin/ruby`）に `rubylibdir` を聞いて埋め込む（無い機械では stdlib の道が空。`GARUBY_RUBYLIBDIR` / `GARUBY_REF_RUBY` で変えられる）。sp4 でビルドするときは確かめる。`Code` は `pool` を持って 152 バイト（テストの上限も 152）
  - [ ] `[P2][M][推定]` 要旨: 本物の `rbconfig.rb` を流せず、Monitor は Thread が無いので不完全。 rbc-1 の残り: 照合先の本物の `rbconfig.rb` を流せない理由 = `File.dirname`、`String#chomp!` / `dup`、Regexp の `gsub`（ブロック付き、`RbConfig.expand`）、`Regexp.quote`、`String#[](regexp)`。`RbConfig.expand` / `fire_update!` と `$(var)` の展開は無い。Monitor: Thread が無いので `wait` は timeout なしだと ThreadError（CRuby は fatal）、timeout 付きは待たずに false、`obj.extend(MonitorMixin)` は `mon_synchronize` が nil に `synchronize` を呼んで NoMethodError（`extend` 自体は入った）、`Thread::Monitor` / `Thread::ConditionVariable` / `Mutex` が無い。`ThreadError` は monitor.rb が無ければ定義する。埋め込みは `$LOAD_PATH` より先に当たるので、`-I` の先に置いた自前の `monitor.rb` / `rbconfig.rb` を読まない（lead がマージで気づいた）。`__rbconfig_paths` が Kernel の private メソッドとして見える 確認 2026-11-29: `RUBY_VERSION` などの定数と `Kernel#extend` は入った（a15, a16）。`MonitorMixin` の `extend` は d4 で `undefined method 'synchronize' for nil`（CRuby は 5）で未済。本物の `rbconfig.rb` を流せるかは走らせていない（未確認）。
  - [ ] `[P2][M][推定]` 要旨: STRESS で新しく timeout した 2 つのうち、`fiber_pool_reuse_1122.rb` が残っている。 追記 2026-11-29（lead、31a3b16 の `make test STRESS=1`、rubyharness 75d33e0）: `fiber_suspended_weak_1120.rb` も STRESS で 120 秒の timeout（known-hangs-stress には無い。agent 4 本の報告では 2026-11-29 の merge 前の base でも timeout、原因は未調査）。そのときの合計は PASS 12780、CRASH 0、WCRASH 0、TIMEOUT 2。 core-9 のマージで lead の m20（rubyharness 561422f）が STRESS で新しく timeout した 2 つ（known-hangs には足していない）: `fiber_pool_reuse_1122.rb` は `RUBY_PATCHLEVEL` で止まらなくなって 10,000 個の Fiber の Enumerator まで進み、STRESS で 5 分を超える（素は 1.2 s で `GC` 定数で止まる）。lead の推定（未計測）: 終わっていない Fiber を回収しない（fiber-1 の残り）ので GC のたびに全部をたどる 確認 2026-11-29: `super_duplicate_module.rb` は done.md へ移した（素でも `GARUBY_GC_STRESS=1` でも 0.03 s で完走し master と同じ出力）。`fiber_pool_reuse_1122.rb` は今は素で 0.3 s で `Enumerator.new` のブロック版（Yielder）の NotImplementedError で止まり、STRESS は 20 s の上限で終わらなかった（それ以上は待っていない）。上の「`RUBY_PATCHLEVEL` で止まらなくなって…素は 1.2 s で `GC` 定数で止まる」の記述は今の素の挙動と違う。 確認 2026-11-30: 直前の「`Enumerator.new` のブロック版（Yielder）の NotImplementedError で止まり」は古い（2026-11-30 lead が確かめた: `crates/garuby/src/yielder.rb` があり、enum-1 の項は `fiber_pool_reuse_1122` の次の止まりどころを `Thread#value` とする）。STRESS の timeout の件は未確認のまま。
  - [ ] `[P2][M][推定]` 要旨: Enumerator まわりの細部と、prelude 起動の費用・gcd +6M の原因が残っている。 oc-2 の残り: 引数付きの `Integer#step` が ArithmeticSequence でない、`StopIteration#result` を持たない（enum-1 の項にも同じ記述、重複）、`size` が CRuby と違って nil のもの（`Range#step`、limit なしの `step`）、`Method#to_proc` の arity が -1、`attr_*` と prelude のメソッドの `Method#inspect` に場所が無い、モジュールの特異メソッドが `Module(Kernel)#puts` と出る。prelude を大きくした起動の費用（+3.5M 命令）と gcd の +6M の原因
  - [ ] `[P2][M][推定]` 要旨: bi-1 の builtin の欠けと既存の不具合が残っている。 bi-1（2026-11-27、merge は下の「済み」）の残り: `pack` は `"C*"` だけ（ほかの書式は NotImplementedError = ScriptError なので `rescue => e` で拾われない。`to_str_mismatch_1122.rb` が「最後まで走る」から外れた）、`Integer#[]` の 2 引数・Range、`fill` のブロック、`tr` は受け手を UTF-8 として読み直す（不正なバイトは置換文字）、Integer のビット演算の命令化（YARV の `opt_and` / `opt_or` / `opt_ltlt`。`run` に触る）。既存の不具合: `1 + :a` の文面（CRuby は ":a can't be coerced"）、`String#inspect` の `\0`（エンコーディングが無い）。上流の差: `Numeric#step` の比較できない step / limit の文面、`String#tr` の引数 1 つ、nil を Integer にするときの文面（master と 4.0.10 で違う） 確認 2026-11-29: `step` のブロックなし（`1.step(10, 3).class` は garuby が Enumerator、CRuby は Enumerator::ArithmeticSequence で、この差は oc-2 の残りに既にある）・`include` の推移・循環した `include` は done.md へ移した（a20, a21, c34）。`pack`（`[1].pack("N")` が NotImplementedError、c28）・`Integer#[]` の 2 引数（c29）・`fill` のブロック（c30）・`1 + :a` の文面（c32）・`\0` の `inspect`（c33）は未済。
  - [ ] `[P3][S]` 要旨: frange-1（2026-11-30）の残り。 Integer 始まり・Float 終わりの Range は動く（`each` / `first(n)` / `size` / `to_a` / `step`（Float で刻む）/ `last(n)`、`NewRange` は NaN を弾く）。18 本のうち Range の止まりを越えて全部通ったのは 8 本（enumerable_lazy・for_in_each_range_1021・infinite_range_each・lazy_generator・lazy_infinite_terminator・lazy_svar_break_1124z・lazy_with_index_generator・range_infinity_first）。残り 10 本の次の止まり: cov_lazy_run_1128（`lazy.zip` / `each_slice` の出力が違う、String 始まりの Range の `each`）、enum_mod_1016（`Module#const_added`）、lazy_alias_inspect_1120（lazy の エラー文面が `collect` / `filter`、CRuby は `map` / `select`）、lazy_and_singleton_send（`Object#itself`）、lazy_object_compat_1018（`fileutils` の `module_eval` に String）、lazy_to_enum_yield_1122（`to_enum` の lazy が空になる）、lazy_with_index_pair_1022（`<internal:lazy>` の Proc に 1 引数、2 引数が要る）、range_bsearch_probe_order_1022（`Range#bsearch`）、range_float_end_redef_1124z（`Integer#<=>` / `succ` の再定義を Range が呼ぶ。garuby は呼ばない）、range_each_unbounded_succ（`String#next`）。ほかに `Range#bsearch` は Float の端でも無い。`(1..Float::INFINITY).to_a` は RangeError（CRuby は終わらない）
  - [ ] `[P2][L][推定]` 要旨: Float の周辺（定数・Math・Rational・Complex・format）がまだ無い。 Float の最小限（fl-1、merge 108236c）の残り（済みの部分は done.md の「user 依頼」）: Float の演算命令の速い経路、Float の端を持つ Range の残り（frange-1 で `each` / `first(n)` / `size` / `to_a` / `step` と `NewRange` は済み。下の frange-1 の項）、`Math`（4）、`floor(n)`（3）、`Float()`（3）、`Rational`（`2 ** -1`、RationalNode で止まるファイルが 12 → 43）、`Complex`、`divmod`、`coerce`、`Float#fdiv`、`%g` / `%a` / `%<name>` / `%{name}`、`Process.clock_gettime` は garuby の起動からの秒（CRuby は絶対の値。差は同じ）。新しく WCRASH: `hash_recursive`・`inspect_recursive`・`recursive_hash_eq_1122b`（FloatNode の先まで進んで、再帰した構造の Rust の再帰で落ちる。既存の `*_recursive` と同じ）。上流の差: 比較できないときの文面に master は ": coercion was not possible" が付く（4.0.10 は付かない。garuby は 4.0.10 の形） 確認 2026-11-29: `Float#round(digits)` は done.md へ移した（`3.14159.round(2)` が master と同じ、c10）。`floor(n)`（ArgumentError、c9）、`Math`（c7）、`Float()`（c8）、Rational の `2 ** -1`（a23）、`divmod`（a24）、`coerce`（a27）、`%g`（a26）は未済。
  - [ ] `[P2][S][推定]` 要旨: File まわりの errno の変換と prelude 実装の形が粗い。 File の `binread`・`basename`・`extname`、ARGV（fa-1）の残り（済みの部分は done.md の「user 依頼」。`File.binread` の errno のクラスは misc-1 で済み → done.md の「Ruby の機能」）: `File` は prelude の 3 つだけで実処理は Kernel の private な `__file_*`、スクリプトのパスは UTF-8 だけ。`docs/optcarrot.md` 2 節の「ARGV を渡す口が無い」は古くなった。上流の差: `File.basename(nil, 1)` の TypeError を master は suffix、4.0.10 は path から検査する（garuby は 4.0.10 と同じ）。 確認 2026-11-29: 最後の一文（Optcarrot は ARGV を読んだうえで次は `FloatNode` で止まる）は古く done.md へ移した。`File.basename` / `extname` は master と同じ（a28）、ENOENT 以外でなく `File.read` 自体が NoMethodError（a29）で errno の変換の項は未済。
  - [ ] `[P2][S][推定]` 要旨: Optcarrot の Regexp は既定の起動では通らない。 Regexp は既定の起動では通らない（`--opt` と、コマンドラインの `-bf` 形の解析だけ。`config.rb:138`）
  - [ ] `[P3][L][推定]` 要旨: prelude を毎回 parse・compile するので起動の命令数が高い。 起動の費用: prelude を毎回 parse とコンパイルする（空のスクリプトで 16.4M 命令、oc-2 の後）。builtin を prelude に足すたびに全ベンチの命令数が上がる
  - 統合（元は core-6（2026-11-27、e5b92bc）の残りの項目）: 起動時のコストは prelude の大きさにほぼ比例する（18 行で約 0.2M 命令）

- **user 依頼（2026-11-27）** `[P1][M]`: 「テスト中の異常な待ちは生産性を下げるので注意してください」
  - 観測（2026-11-27、core-1 の agent のログ）: 1 機能ごとに関門を全部回して 28〜41 分（`make test` 6.5〜15 分、`make test STRESS=1` 17〜26 分）。約 2 時間半の作業のうち 2 時間強が関門の待ち。開発機は別 session の負荷で load 25〜30（16 コア）
  - 原因の候補（どれがどれだけかは未計測）: (1) STRESS の全体を commit ごとに回した、(2) ハングするテストが timeout まで待つ（通常 4〜5 本 × 15 秒、STRESS 7 本 × 120 秒: `puts_recursive_array`、`range_huge_walk2_1125`、`range_minmax`、`range_minmax_endless`、`array_1124c`、`array_join_recursive`、`deep_nested_eq_stack_1124` など）、(3) `JOBS ?= 2`（16 コア）、(4) 落ちたテストのコアダンプを apport が処理する
  - 済み: 関門の回し方を CLAUDE.md に書いた（commit ごとは触った範囲、全体と STRESS はまとめて 1 回）
  - `JOBS=8` で 1 回測った（2026-11-27 05:47〜05:59 JST、2c286b2、load 21〜37、core-2 の agent と同時）: `make test` 4 分 02 秒、`make test STRESS=1` 8 分 20 秒。`JOBS=2` のときは 6.5〜15 分と 17〜26 分（別の時刻・別の負荷で、反復なし）。→ user 2026-11-27「並列度は他のセッションも走ってるから低く行きましょう」: `JOBS` は 2 のまま、上げて回さない
  - 2026-11-27 11:1x JST: user「30分まわりっぱなしだけど意図的？」（STRESS の関門で `array_1124c.rb` が 120 秒の timeout まで回っていた）を受けて、timeout まで待つだけの既知の 6 本（STRESS は 7 本）を `tools/known-hangs.list` / `tools/known-hangs-stress.list` に入れ、Makefile の `SKIP_LIST` の既定にした（`make test SKIP_LIST=` で全部走る）。直したら行を消す
  - [ ] `[P2][S][推定]` 要旨: ハングする既知のテストの根本の直しが残っている。 残り: ハングそのもの（再帰した Array の `puts` / `join`、大きい Range）を直す 確認 2026-11-29: 「`SKIP_LIST` に入れる」は done.md へ移した（Makefile:12 の `SKIP_LIST ?=` と `tools/known-hangs.list` を確認）。ハングそのものを直すことは未済（known-hangs.list にまだ range_huge_walk2_1125 などがある）。
  - [ ] `[P3][S][推定]` 要旨: `uniprop_forms_1125p2.rb` の TIMEOUT は照合側（CRuby master）の遅さか、Regexp が進んだ後の garuby 側の遅さかを確かめる。 `uniprop_forms_1125p2.rb` の TIMEOUT（m13 の `--no-opt`、m14 の通常と `--no-opt` で 1 本）は garuby ではなく CRuby master の照合の実行が遅い（2026-11-27 lead が 1 回測って 102.9 s。garuby は 28 行目の RegularExpressionNode で 0 s で止まる）。Regexp が入って garuby がその先へ進むと、garuby の側も遅くなるか確かめる

積み残しの課題。分類ごとに、優先度順（P1 が先）。
計測の記録は `~/ruby/src/trials/`、案の採否は `~/ruby/src/ideas/` にある。

印の読み方（2026-11-27 の整理で付けた。見積もりなので lead が直す）:

- 優先度: `[P1]` いまの最優先「言語の中核を広げる」に効くもの、または user 依頼。`[P2]` CRuby 互換・設計の原則（`docs/current_goals.md` の 1〜3）。`[P3]` 性能・計測・保守（同 4、「低い優先度」）。
- 難易度: `[S]` 照合先がはっきりしていて数時間。`[M]` 1 日程度。`[L]` 設計か計測が要る。
- `[推定]`: 項目の文面から読み取れず、整理した agent が推定した印。
- 「要確認(stale?)」（括弧は半角。`tools/check_todo.rb` が拾う全角の括弧の形とは別）: 現状のコードと食い違いそうな項目に付いていた疑いの印。確認したら 確認 YYYY-MM-DD: の行を付けて印を外す。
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
  （2026-11-29 に確認: `crates/garuby/src/insn.rs:377` の `can_raise` は `Lit` / `Defined` / `GetLocal` / `SetLocal` / `NewArray` などの一覧以外は真で、`GetGlobal` / `SetConstant` は core-14 で外された（警告が例外を出しうる）。上の「`lit` / グローバル変数 / 定数代入以外」の記述は古く、粗いままである点は変わらない。）
- **dead code elimination** `[P3][M][推定]`: 使われない値が残る。
  使われない値（局所変数の初期値の `lit nil` など）が残る。
- **operand の幅** `[P3][L]`: 線形コードの `Op` を 16 バイトから 8 バイトに縮めたい。
  線形コードの `Op` は operand が `u32`、1 命令 16 バイト。`u16` にすると
  8 バイトに収まる。上限 65,536（1 関数の SSA 値の数）を超える関数用の広い形式か、
  レジスタ割り当てによる slot 再利用が要る。`lit` の 64 ビット即値は定数表へ。
  当面 `u32` のまま。コードが大きいベンチで効くかを先に測る。

## インタプリタ


- **builtin の呼び出しでフレームを積む費用が 1 回 25 命令** `[P3][M]`（control frame stack の段 4、ec78f19。見積もりは約 15 命令。`array_access.rb` +4.0 %、`aryidx.rb` +4.4 %、`block.rb` +1.8 %、命令数）: user 2026-11-27「今のままでよくて、TODO にいれときましょう」。内訳（agent の逆アセンブル）は深さの検査、`Vec::push` の容量の検査、項目の store 10 個、長さの store、pop。案: (1) builtin のフレームは backtrace に要る項目だけを書く軽い形にする、(2) builtin はフレームを積まず、入れ子の `run` に入るときだけ名前を残す（1〜2 命令の見込み、builtin をまたいだ情報は弱くなる）。`Frame` は 48 バイト（56 バイトだと fib / tak / gcd が少し多く、builtin は 2 命令少ない）

- **夢の選択肢: Rust から VM を一切起動しない** `[P3][L]`（user 2026-11-27「まぁつまんなくはあるんだよね。『絶対に Rust からの VM 起動を許さない』と extreme を狙うのはアリ。だけど、ASTrust と比較しづらくなるから、いいかな。TODO に夢的選択肢としてかいておいて。」）: builtin（Rust）が Ruby のメソッドやブロックを呼び直す経路を無くす（ブロックを呼ぶもの・callback を呼ぶものを Ruby で書くか、Lua の `lua_callk` のように VM に続きを返す形にする）。そうすれば Fiber の切り替えは VM の列の入れ替えだけになり、機械スタックの切り替えも unsafe も要らない（mruby に近い作り。mruby は C 関数をまたぐ yield をエラーにしている）。採らなかった理由: ASTrust（Fiber ごとの機械スタック）と比べにくくなる。今回は saruby 式を採った（docs/current_goals.md）

- **1 命令あたりの機械語が多い** `[P3][L]`: loop は 1 反復 9 命令で約 266 機械語命令。
  loop は 1 反復 9 命令で約 266 機械語命令（LTO あり、
  線形コード、658ca62）。レジスタアクセスの境界チェック、`Op` の 16 バイト読み込みなどが候補。
  未測定。`run` が大きくなるとホットな変数がスタックに落ちる（6c1d403 で loop +9 %）ので、
  `run` には単純な命令だけを置き、ほかは `slow_op` に出す形を保つ。
- **Integer 再定義チェック** `[P3][M][推定]`: 演算子命令ごとにフラグを読むコスト（fib +2.9 %、loop +6.0 %）を通常経路から消したい。
  演算子命令ごとにフラグを読む（命令数で fib +2.9 %、
  loop +6.0 %）。再定義時に Op 列を書き換える、などで通常経路から消せる。 確認 2026-11-29: 未確認（`integer_redefined` は無く、演算子ごとの `redefined: [u16; NBOPS]`（crates/garuby/src/vm.rs:381）になっている。通常経路で毎回フラグを読む費用が残っているかは `run` の経路を読まないと決められないので見ていない）
- **レジスタの境界チェック** `[P3][M][推定]`: `regs[base + i]` の `Vec` 境界チェックを減らしたい。
  `regs[base + i]` が毎回 `Vec` の境界チェックをする。
  フレームを確保するときに一度だけ確認し、以後は安全なスライスで持つ形を検討。
  unsafe は増やさない方針。
- **inline cache の無効化が粗い** `[P3][M][推定]`: メソッド定義のたびに全キャッシュが無効になる。
  `define_method` のたびに全キャッシュが無効になる
  （世代 1 個）。クラスごと・メソッド名ごとにする。
  （`crates/garuby/src/vm.rs:191` の `serial` は「every method definition」で無効化すると書いている。`define_method` に限らない）

## Ruby の機能

- **方針（2026-11-26）**: builtin（Array・Hash・String のメソッド、prelude）は増やさない。
  runtime を ASTrust と共有するかは、ASTrust の moving GC ができてから決めるので、それまでは
  テストに要る最小限だけにする。進めるのは言語の中核（コンパイラ・VM）。優先順は
  `docs/coverage.md` の rubyharness の集計（`A::B`、`def obj.x`、`class << x`、`&.`、
  `defined?`、`alias` ...）。

### P1

- **core-7（2026-11-27、752bb52）の残り** `[P1][S]`: `method_missing`・ブロック引数の `to_ary`・`$!` の読み取り専用を入れたときに残したもの（agent の報告）。
  - `method_missing` を多用する負荷の時間は未計測（毎回 `send_miss` と `lookup` を通る）

- **core-6（2026-11-27、e5b92bc）の残り** `[P1][M]`: core-1〜5 の残りを片付けたときに残したもの（agent の報告と lead の監査）。
  - 演算子の可視性は「レシーバが self と同じ値か」で判定している（`x = self; x + 1` も通る。CRuby は構文で `self` と書いたかを見る）
  - `get_constant` が参照のたびに `ancestors` の Vec を作る（gcd で目立つ。core-6 で gcd が −180M になったのはこの経路の判定が 1 つ減ったため） 重複: P3「定数の探索に cache が無い」（先頭ブロックにあった fiber-1 の計測の項目もそこへ統合した）
  - 上流の差: `to_ary` が Array 以外を返したときの TypeError の文面が master は "can't convert X into Array"、4.0.10 は "to Array"（garuby は master に合わせた）

- **core-5（2026-11-27、1e98dda）の残り** `[P1][S]`: パターンマッチを入れたときに残したもの（agent の報告）。
  - 対象なしの `case/in` は unsupported
  - パターンの要素は deconstruct した Array に `array_element` などで触る（CRuby は `[]` を send。`[]` を再定義した Array の subclass でだけ違う）
  - パターンのファイルの次の止まりどころ（範囲外）: refinements、`detailed_message` 確認 2026-11-29: Struct・Float・Regexp・`Exception#backtrace`・`Module.new` は done.md へ移した。`detailed_message`（NoMethodError、d8）は未済、refinements は見ていない。
  - 命令数の測定で、gcd の 1 回が +78M 命令になった。agent の推測は定数の表（std の `HashMap`、プロセスごとに hash の seed が変わる）の衝突で、確かめていない。決まった seed の hasher にすれば命令数の比較が安定するはず

- **core-4（2026-11-27、69be3eb）の残り** `[P1][M]`: `def` の中の `def`・`undef`・可視性・`alias_method`・Proc の中の `yield`・ブロックの中の引数なし `super` を入れたときに残したもの（agent の報告と lead の監査）。
  - 可視性は builtin からの `Vm::send` では検査しない（CRuby は `+` なども検査する） 確認 2026-11-29: 二項演算子の遅い経路の可視性は done.md へ移した（private な `+` を `V1.new + 1` で呼ぶと master と同じ NoMethodError、b14）。builtin からの `Vm::send` は未確認（CRuby の builtin は多くが可視性を見ない `rb_funcall` で、同じかどうかは個別に調べていない）。
  - メソッドの中で引数なしの `private` を呼ぶと、使われない default visibility の項目が残る（害はないが CRuby と違う）
  - protected なメソッドは inline cache に入れない（`self` で答えが変わるため）。呼ぶたびに探索する（lead の監査、未計測）
  - ブロックを持つメソッドの中で Proc / lambda を作るたびに、メソッドのブロックも Proc にして `ProcData::outer` に持つ（`block_to_proc` が再帰で割り当てる）。同じブロックから作るたびに別の Proc になる（CRuby は環境を逃がすのは 1 回）（lead の監査、未計測）
  - 特異クラスを持つオブジェクトのエラー文面が "an instance of X"（CRuby は `#<X:0x…>`）
  - `module_function` と、その区間の `attr_*` は CRuby と一部違う
  - KeywordHashNode の 11 ファイルは `IO.popen([..., err: …])` で、次は Regexp と IO で止まる
  - この辺りのテストの次の止まりどころは範囲外の builtin: `public_method_defined?`、`NoMethodError#name` 確認 2026-11-29: `private_instance_methods`・`instance_method`・`method`・`define_method`・`extend`・`class_eval`・`$!` は done.md へ移した（a13, c18, b59, b57, a16, c19, b8）。`public_method_defined?`（c16）と `NoMethodError#name`（c17）は未済。
  - why.rb の上位（core-4 の後）: Regexp 393、Float 332、CaseMatchNode 13

- **core-3（2026-11-27、4a845e1）の残り** `[P1][M]`: Splat・分解・クラス変数・補間つき Symbol・`...` を入れたときに残したもの（agent の報告と lead の監査）。
  - `intern` 命令は UTF-8 でないバイト列を置換文字に変えてしまう（`String::from_utf8_lossy`、lead の監査）
  - 多重代入の `*rest` の前後の左辺は各 65,535 個まで（超えるとコンパイラが panic、`pack16`）
  - why.rb の次の上位（core-3 の後）: KeywordHashNode 13 確認 2026-11-29: `def` の中の `def`・`undef`・`CaseMatchNode` は done.md へ移した（b26, b27, b40）。KeywordHashNode 13 は確かめていない（未確認）。
    - 重複: `def` の中の `def`（P2）、`extend`、`prepend`、`alias`、`undef`、`private` などの可視性（`undef`）、多重代入、文字列補間、`when *list`、`case ... in`（CaseMatchNode）

- **core-2（2026-11-27、845a1d1）の残り** `[P1][M]`: 引数まわりを入れたときに残したもの（agent の報告）。
  - `&:sym` で渡したブロックはキーワード引数を位置引数で渡す
  - `g(&)` は呼ぶたびに Proc を作る
  - `Code::block_level` を u16 にした（`Code` を 128 バイトに保つため）。ブロックの入れ子が 65,536 を超えるとコンパイラが panic する
  - 命令数はベンチ 4 本（fib / while / tak / gcd）だけ測った。ブロック呼び出しと `*rest` を持つメソッドの呼び出しは未計測

- **core-1（2026-11-27、2c286b2）の残り** `[P1][S]`: `&.`・`defined?`・`__FILE__`・`alias` を入れたときに残したもの（agent の報告。ファイル数は `why.tsv` の grep）。
  - `defined?(@@x)`、`defined?($1)`、`defined?($&)` は unsupported のまま
  - `String::Comparable`（GetConstantFrom）が Object 経由で見つかる（CRuby は NameError）。`defined?` の側だけ Object を除いている
  - `defined?` と `__FILE__` の String を毎回作る（CRuby の `defined?` は frozen な String を返す）
  - `alias` のシンボルが補間のとき（`alias :"a#{x}" b`）は unsupported
  - `docs/bassan.html` の 5 章・5b 章・9 章の「まだ無い」の記述（Proc、ヒープ、`raise "msg"`）も古い（2026-11-27 の republish で確認） 確認 2026-11-29: 表の `singleton_class` と `get_constant_from` の行（165・183 行）、見出しの「命令 31 種」（grep 0 件）は done.md へ移した（この項目の元の文面の「5 章・5b 章・9 章の…」以降はそのまま残した）。`ruby tools/check_bassan_doc.rb` は 59 / 59。313 行目に「例外オブジェクトとクラスはまだヒープに無く…`raise "msg"` は書けません」が残っているので未済。Proc の記述と 9 章は見ていない（未確認）。
- **STRESS でだけ timeout するテスト** `[P1][M]`: `deep_nested_eq_stack_1124.rb` は通常は ok、`GARUBY_GC_STRESS=1` では 300 秒を超える（core-1 の agent、load 30〜60 のとき）。出力が正しいかは未確認。先頭の「テスト中の異常な待ち」の一部（`tools/known-hangs-stress.list` に入っていて STRESS の既定では飛ばす。ハングそのものは未解決）


### P2

- **Proc の残り** `[P2][M][推定]`: `define_method`、`instance_exec`、`curry`、`Method` など多数が無い。
  `curry`、`>>` / `<<`、
  `Proc#parameters`、`Proc#==`、
  `proc` に渡したブロックの `return` の
  orphan 判定以外の細部（`break` は常に LocalJumpError）。
  （ブロックの `&b` 引数とキーワード引数、匿名の `&` は上の「メソッド・ブロックの引数の残り」へまとめた。
  2026-11-27 に確認: `define_method` / `parameters` / `method` は NoMethodError） 確認 2026-11-29: `define_method`・`instance_exec` / `instance_eval`・`Method` オブジェクトは done.md へ移した（b57, b58, t9, b59）。`curry`（b53）・`>>` / `<<`（b54）・`Proc#parameters`（b55）・`Proc#==`（`dup` が TypeError、b56）は未済。
- **特異クラスの残り** `[P2][M][推定]`: オブジェクトの特異クラスの名前にアドレスが無い。
  オブジェクトの特異クラスの名前が `#<Class:#<Object>>`（CRuby はアドレス付き）。
  特異クラスを持ったオブジェクトは `class` が変わるので、そのオブジェクトへの send の inline cache は外れる（cache は class で引く）。 確認 2026-11-29: 特異クラスの特異クラス・`singleton_class` / `define_singleton_method` / `singleton_methods` は done.md へ移した。名前は `p Object.new.singleton_class` が master `#<Class:#<Object:0x000075b9c5d69fc0>>`、garuby `#<Class:#<Object>>` で未済。inline cache の件は見ていない（未確認）。
- **定数の残り** `[P2][M][推定]`: `Module#constants` / `const_defined?`、`Module.nesting`、`const_missing`、`private_constant` などが無い。
  `Module#constants` / `const_defined?`、
  `Module.nesting`、`const_missing`、`autoload`、
  `private_constant`、
  メソッドの中の定数代入を SyntaxError にすること。
  確認 2026-11-29: `Module#const_get` / `const_set`・`A::B ||= v`・ConstantPathTargetNode・定数の再代入の警告・`X = Class.new` の名前は done.md へ移した（b61〜b65、c23）。`constants`（b70）・`const_defined?`（b69）・`Module.nesting`（b66）・`const_missing`（b68）・`private_constant`（b67）は NoMethodError / NameError で未済。`autoload` と「メソッドの中の定数代入」は見ていない（未確認）。
- **ヒープオブジェクトと GC** `[P2][L]`: 残りは Symbol（動的）・Bignum。
  Symbol（動的）、Bignum。
  runtime を saruby（astrust）と共有するかは、astrust 側が precise moving になってから決める。 確認 2026-11-29: String・Array・Hash・Float のヒープは done.md へ移した（c14 の `1.5e300`、c879b0d・fl-1）。`2**100` は NotImplementedError「the result is not a Fixnum (Bignum is not implemented)」（c12）で Bignum は未済。Symbol（動的）は `"foo1".to_sym` が動くのを見たが（d12）ヒープ化されているかは未確認。
- **Hash の default proc** `[P2][S]`: 残りは `default_proc=`・`to_proc` など。
  `Hash.new { }` と `[]` は対応。`default_proc=`・
  `to_proc` などは未対応。 確認 2026-11-29: `fetch` は done.md へ移した（`{a: 1}.fetch(:a)` が master と同じ、b49、crates/garuby/src/hash.rs:287）。`default_proc=`（b51）と `to_proc`（b52）は NoMethodError で未済。
- **Hash のキーに使う String は複製するが freeze しない** `[P2][S][推定]`: （CRuby は freeze する）。
  （2026-11-27 に確認: `String#frozen?` が無い）
  重複: 先頭の「core-11 の残り」の「Hash のキーの String を複製して freeze する件は、garuby に frozen の状態が無い…ので見送り」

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
  後ろから探す。深い再帰の中で外れた Proc の `return` は遅い。 確認 2026-11-29: 未確認（`Vm::homes` はもう無い（`grep homes crates/garuby/src` が 0 件）。home はフレームの `home` serial（crates/garuby/src/vm.rs の `Frame::home`）になった。orphan 判定の探索が線形のままかは経路を読まないと決められないので見ていない）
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
- **外部メモリ（external bytes）を数えていない** `[P3][S][推定]`: Bignum を入れるときに要る。
  ASTro は GMP などの外部割り当ても閾値に
  足す。Bignum を入れるときに要る。

## 例外の表示

- **SystemStackError の深さ** `[P3][S][推定]`: garuby は 10,000 段で打ち切る。
  garuby は 10,000 段で打ち切る（CRuby は約 10,900 段、
  ネイティブスタックの大きさで決まる）。control frame stack を入れるときに見直す。 確認 2026-11-29: 未済（cfs で `MAX_FRAMES` = 10,000 のフレーム数の上限になった（crates/garuby/src/vm.rs:279）。`def dd(n); $d = n; dd(n+1); end` を SystemStackError まで再帰させた深さは garuby 9998、CRuby master 10919（t8）。メッセージ「stack level too deep」は同じ）
- **backtrace の段を例外ごとに String で作る** `[P3][M][推定]`: ラベルの `format!` が例外を制御に使うループで重い。
  例外が handler の無いフレームを抜けるたび、
  ラベル（`Object#foo` など）を `format!` する。例外を制御に使うループでは重い。
  ラベルは（関数, 所有クラス, 名前）のまま持ち、表示するときに作る形にする。
- **`Did you mean?`**（did_you_mean）と error_highlight は出さない `[P3][S][推定]`: テストの期待値は
  `ruby --disable-error_highlight` で作っている。

## 計測

- **ベンチを増やす** `[P3][M]`: fib / tak / loop / gcd の 4 本は全部 Fixnum と呼び出しだけ。
  いまは fib / tak / loop / gcd の 4 本で、全部 Fixnum と呼び出し。
  例外を実際に投げるもの、クラスとメソッド探索が効くもの、ブロック（`times` の中で捕捉変数を
  更新する）を足す。
- **LTO の時間での裏取り** `[P3][S]`: 命令数では 6〜14 % 減。時間では未計測
  （`ideas/measuring/garuby-release-lto.md`）。

## 環境

- **Bash の sandbox が動かない** `[P3][L][推定]`: `apply-seccomp: ... Permission denied`（nested userns の制限）。
  作業はすべて sandbox を外して実行している。
