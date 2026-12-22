# 済みの記録

`docs/todo.md` の整理で、済みの項目をここへ移す（文面は変えない。元の節見出しの下に、新しい順）。

## user 依頼
- [x] `[P1][S]` 名前の残り: `crates/garuby/src/jit/mod.rs` の `--jit-dump=` の値 `hir` / `lir` と定数 `DUMP_HIR` / `DUMP_LIR`、USAGE の文面を `kassan` / `tossan` に（jit-s0 が作った所。garuby の source は段 2 の team jit-2 が編集中なので jit-1 は触らなかった） → 済み（jit2-light 2026-12-22）: `--jit-dump=kassan,tossan,asm`、`DUMP_KASSAN` / `DUMP_TOSSAN` / `DUMP_ASM`、USAGE。`--jit-dump=hir` は usage error（tests/run.rs `jit_counters`）
- [x] `[P1][M]` 要旨: stage 0 で入れなかったもの（docs/jit.md 5 の表の 4・5 行目の一部）: `Op::EnterJit` と `Vm::jit_err`・ヘルパーの入口。機械語を呼ぶ `unsafe`（J3・J4）と一緒でないと形が決まらないので stage 2 で入れる。入れたら `--jit` 無しの命令数（fib / tak / loop / gcd / Optcarrot、±0.3 %）を取り直す（`run` の `match` に variant が増える） → 済み（jit2-light 2026-12-22、docs/jit.md 5.2）: `Vm::jit_err`、入口は `jit/enter.rs`（J3・J4、docs/unsafe.md 3.3）。`Op::EnterJit` は足さず `Op::Enter` の operand に入れた（variant を足すと `--jit` 無しの gcd が actual 7,083.69M、expected 7,041.56M ±0.3 %）。`--jit` 無しの 5 本は master から +0.03 % 以内（docs/jit.md 5.2 の表）
- [x] `[P2][S]` 要旨: JIT モードの数える op（`enter` / `loop_head`）は `slow_op` → `opt_op` → `other_op` 経由で 1 回約 112 命令（fib `--jit` 13,440.8M / 無し 10,095.7M、loop 11,418.4M / 5,717.8M）。stage 2 でコンパイルできなかった関数・しきい値を過ぎた関数が数え続けない形にする（op を書き戻す、または `run` で数える）。しきい値は呼び出しとループで同じ 30（`jit::DEFAULT_THRESHOLD`）: stage 2 / 4 で分けて決める → 済み（jit2-light 2026-12-22）: しきい値で `Enter` はコンパイル済みの形か `Jump` に、`LoopHead` は `Jump` に書き換わる（数え続けない）。しきい値を呼び出しとループで分けるのは段 4（OSR）で
- [x] `[P2][S]` 要旨: `cargo test` に JIT の 4 モード（`ruby_programs_with_jit*`）を足した分の時間。exit stress は guard が無い間は JIT だけのモードと同じことを走らせている（stage 2 で意味を持つ）。待ちが長いなら stage 2 まで exit stress を `#[ignore]` にする → 済み（jit2-light 2026-12-22）: exit stress は guard の N 回に 1 回 side exit を取る（tests/run.rs は 3 と 1 で流す）
- [x] `[P1][S]` 名前（user 2026-12-22「じゃあそれでいこう」）: HIR = KASSAN、LIR = TOSSAN（design.md 2 の表に書いた）。docs/jit.md の HIR / LIR の呼び名と、jit-s1 の `crates/jissan` の LIR のモジュール名・型名を、段 0・1 のマージのときに lead がそろえる（agent が docs/jit.md を編集中なので今は触らない） → 済み（jit-1 2026-12-22）: `crates/jissan` の `lir.rs` を `tossan.rs`（`jissan::tossan`）にし、コメント・エラー文面・Cargo.toml の LIR を TOSSAN に。docs/jit.md・docs/unsafe.md 3 章・todo の jit-s1 の項の HIR / LIR を KASSAN / TOSSAN に（語の置き換えだけ）。garuby の `--jit-dump=` の値は todo の「名前の残り」
- [x] （jit-s0 2026-12-22、docs/jit.md 5 の stage 0「滑走路」。機械語は出さない）動かないスタック（`regs` / `frames` を固定容量で 1 回だけ確保、main 16,777,216・Fiber 2,097,152 レジスタ、尽きたら SystemStackError。docs/frames.md 1.2・6）、`lower` の対応表 `LowerMap`（値 → レジスタ、命令 → pc、ループの頭。`--jit` のときだけ作る）、`--jit` / `GARUBY_JIT*` と数える命令 `Op::Enter` / `Op::LoopHead`（JIT モードだけ）、`GARUBY_JIT_STATS`、テストのモード（`tests/run.rs` の 4 つ、Makefile の `JIT=1`）。`--jit` 無しの `--dump-code` は master と同じ（393 本）。命令数（`--jit` 無し、master → stage 0）: fib 10,095,732,546 → 10,095,714,730、tak 33,153,735,986 → 33,153,838,773、loop 5,717,665,674 → 5,717,765,867、gcd 7,041,452,915 → 7,041,556,776、Optcarrot 47,806,564,369 → 47,819,200,553、`p 1` 17,584,601 → 17,591,357。rubyharness PASS 420808（master 420808、`JIT=1` 420807: hand の 1 行は乱数の `sample(random: nil)` で回ごとに動く）。`unsafe` 29 のまま
- [x] （fix-49 2026-12-16、fix-43 の方法で t/hand 3031 本の stdout を CRuby master と行集合で比べた。一致 886 → 897 本、差 1〜5 行 387 → 378 本）`Hash#sum { }` を Enumerable の補償和へ（actual 0.6000000000000001、expected 0.6）、`Regexp.new(src, "mix")` の文字列 option（actual `/a/`、expected `/a/x`。不明は ArgumentError）、`Array#-` の Regexp（actual `[/a/]`、expected `[]`）、`Exception#==` が他 class の `#exception` を通す、`with_index` の引数なしの inspect（actual `with_index(0)`、expected `with_index`）、`Range#include?` の String 端（`("a".."zz").include?("bb")`、beginless / endless は TypeError）、`Set#delete?` の frozen（actual nil、expected FrozenError）、`Complex ** 負の整数` の exact な part は Rational（actual `((1/2)+0i)`、expected `((1/2)+(0/1)*i)`）。テスト `tests/rb/hand_tail_fix49.rb`
- [x] （fix-48 2026-12-16、why.rb ok 1674 → 1678 / 3050）`Kernel#singleton_method`（own singleton class と extend / prepend した module、ext.rb）、`NameError.new(receiver:)`、`alias :"a#{x}" b`（隠しメソッド `__alias_method` が caller の cref の定義先を引く）、alias / undef の NameError の `name` / `receiver`、`$stdout` が IO でない object（String を含む）自身への `puts` / `print` / `p`（rb_io_puts / rb_io_print: 行ごとの `write(line, "\n")`、write の arity が 1 なら 1 引数ずつ、空行は `"\n"` だけ、`print` は object 自身を write）。テスト: fix48_small / fix48_alias / fix48_redirect。
- [x] （fix-47 2026-12-16、why.rb の局所な止まり、ok 1666 → 1674）Numeric のサブクラスが継ぐ `zero?` / `positive?` / `negative?` / `div` / `modulo` / `%` / `divmod` / `remainder` / `fdiv` / `quo` / `floor` / `ceil` / `round` / `truncate` / `-@` / `+@` / `<=>` / `coerce` / `numerator` / `denominator` / `finite?` / `infinite?`（ext.rb）、`Float#floor` / `ceil` / `truncate` の桁数（CRuby の rb_float_floor）、`Float#round` の `half:` と桁数 > 14（late.rb の `__round_kw`、Rational 経由）と桁数の `to_int`、`Array#[]=` / `fill` の `to_int` 引数、`String` 以外の begin を持つ Range の `step`（`+` / `<=>`、String / Symbol は each の飛ばし、late.rb の `__step_generic`）、`String#<<` の Integer（codepoint）と `concat` の複数引数。テスト: fix47_small。
- [x] （fix-46 2026-12-16、why.rb の局所な止まり）`Integer(str, base)` / `exception: false` / `0d19` / `0_8`（kinteger.rb、1 引数の速い経路は Rust のまま）、Bignum の `rand` / `Random#rand` / 範囲（CRuby の limited_big_rand）、`1..3r` など `<=>` で作れる Range（NewRange が `<=>` に落ちる）と begin が nil の Range、fixnum の端（2**62）の panic（`Range#first` / `last`・`Float#step` の size・`object_id`・`Array#*`・`[]=` の巨大な index は IndexError）、begin 無しの `Array#[]`、`String#[]` / `[]=` / `slice!` の Range の端の `to_int`、`"%d" % obj_with_to_ary`、Bignum の index（long に収まるもの）。テスト: rand_bignum / integer_base / bignum_index / range_edges46。
- [x] （fix-45 2026-12-16、fix-43 / bignum-1 の残りから）`Integer.sqrt`（Bignum 可、負は Math::DomainError）、`Integer.try_convert`、`Integer#gcdlcm`、`String#squeeze` / `squeeze!` / `tr_s` / `tr_s!`、`MatchData#named_captures(symbolize_names:)` を ext.rb に足した（actual: NoMethodError、expected: CRuby master と同じ値。`tests/rb/fix45_small_builtins.rb`）。`ruby tools/why.rb` は 3044 本が全部 ok（止まる理由はもう無い）なので、差の側の局所のものを選んだ。
- [x] （gates-1 2026-12-16、startup-2 の報告）`cargo test` が環境で落ちる件。(1) `env_minimal.rb` は `ENV.key("2")` / `ENV.rassoc("2")` が呼び出し側の最初の値 "2" の変数（`SHLVL=2`）に当たっていた（actual: `"SHLVL"` / `["SHLVL", "2"]`、expected: `"FIX4_Y"` / `["FIX4_Y", "2"]`。SHLVL=9 では通る）: 値を呼び出し側の環境に無い `fix4-unique-value` の変数 `FIX4_K` にし、.expected は CRuby master で作り直した。(2) `time_new.rb` は `ENV["TZ"]` を出し .expected は TZ 未設定（actual: `"Asia/Tokyo"`、expected: `nil`）: `tests/run.rs` の `output()` が子に `TZ` を渡さない。ほかの tests/rb・tests/error を ENV / Time / `$$` / Dir.pwd / rand / hash で grep して確かめ、残りは決まった値か `$$` を名前にした一時ディレクトリだけ。`cargo test --release` を SHLVL=1・2・9（TZ=Asia/Tokyo 付き）と `env -i HOME PATH` で流して全部通る。
- [x] （gates-1 2026-12-16、deepnest-1 の残り）debug build の `cargo test` が `fiber_deep_nest.rb` で SEGV（release は通る）: gdb で `Reader::node` の再帰（prism.rs の `READ_FRAME` 1 KB/段が debug の frame より小さい）。`READ_FRAME` を `cfg!(debug_assertions)` のとき 16 KB にした（release は 1024 のまま、コードは同じ）。debug build で `fiber_deep_nest.rb` が .expected と一致。続けて debug の `cargo test` 全体を流すと `ruby_programs_under_gc_stress` が `string_more.rb`（debug + STRESS で 103 s、load 6）で run.rs の 60 s に当たったので、debug のときだけ 300 s にした（debug で全部通る: 160〜170 s）。
- [x] （gates-1 2026-12-16、`weak_side_tables.rb` の STRESS の上限際）原因は live set ではなく、死んだ object の singleton class が `Vm::classes` に残り `collect_heap` が毎回全部走査すること（GC の項の新しい todo）。素の出力は CRuby master と一致（cmp）。`tools/known-hangs-stress.list` へ理由付きで足した。
- [x] （startup-2 2026-12-16、startup-1 の todo）prelude.rb のめったに使わない 21 メソッドを ext.rb へ移した: Comparable#`between?` `clamp`、Enumerable#`entries` `member?` `one?` `none?` `grep_v` `find_index` `take_while` `drop_while` `reverse_each` `each_cons`（`__conses` も）`group_by` `partition` `tally` `each_entry` `minmax_by`、Hash#`transform_keys` `values_at` `fetch_values` `compact` `delete_if` `keep_if`（prelude の 175 行、1 行 約 30K 命令）。起動（`p 1`、instructions:u、3 回の最小〜最大）: 25,497,263〜25,497,707 → 20,208,324〜20,210,141（-5.29M）。fib 10,103,606,652 → 10,098,402,387、tak 33,161,680,195 → 33,156,413,709、gcd 7,049,391,053 → 7,044,181,091、loop 5,725,604,149 → 5,720,396,208、Optcarrot（checksum 59662）47,875,626,184 → 47,869,462,924（各ベンチ、起動の分だけ減った。Optcarrot で ext.rb が読まれるかは直接は確かめていない: 減りが起動の分と同じ桁で、読み込みの増えは見えない）。移す前に分かった穴を塞いだ（vm.rs、cold な経路だけ）: (1) ユーザーの上書きが移した名前に `super` すると NoMethodError だった（`op_super` が ext.rb を読んで引き直す）、(2) `alias_method` / `alias` / `undef_method` が移した名前で NameError だった（complex.rb の `undef_method :between?, :clamp` が先に当たった。両方が ext.rb を読む）。テスト `tests/rb/lazy_prelude_moved.rb`（super / reflection / alias / 各メソッド、CRuby master と一致）と `lazy_prelude_moved2.rb`。残りは todo「startup-2」。
- [x] （startup-1 2026-12-16、lead 依頼）起動の命令数（`garuby p1.rb`、`p 1` だけ、perf stat instructions:u 3 回）の増えの帰属と戻し。実測（最小〜最大）: 1b1657b 25,716,637〜25,716,995 → 89c477c（freeze-1）25,752,467〜25,753,155（+35.8K）→ a3356d7（freeze-2）+1.2K → d6285d8（lazy-2）+3.4K → 4f27055（stress-3）+0.4K → e8f6ead / d47ddd5 ±0.5K → 9a3d12b（deepnest-1）25,803,255〜25,804,207（+46K。prelude には触れていない: `Compiler::expr`（全ノードが通る）の native_floor の検査と、その Err を作る式。(2) で 28K 戻り、残り約 18K は検査そのもの）→ 7c3419e（synerr-1）+0.2K → 69ea2d3（fix-43）25,837,400〜25,837,611（+33.7K。prelude の `__conv` / `__check_frozen` / `__dup0` の行が主と見ている。Rust 側との切り分けはしていない）→ b73ab83（fix-44）25,830,827〜25,831,975（-6K）。起動のほぼ全部が prelude の parse + compile（callgrind: compile_unit 66 %、pm_serialize + Reader 約 60 %）で、コード 1 行（BASSAN の命令で数えて）あたり約 7〜8K 命令。直し: (1) prelude.rb の Proc / Method の `>>` `<<` `curry`（60 行）を ext.rb に移した（12-11 の 735f7ce が prelude に書き戻したので、fix-10 の `procext.rb` と `method_missing` の stub は死んでいた: 消した。kwargs を通す今の版をそのまま ext.rb へ。最初の呼び出し・`respond_to?`・`method` / `instance_method` は ext.rb の仕組みで読まれる）、(2) `Compiler::expr` のエラー作りを `#[cold] #[inline(never)]` の `too_deep` に出した。結果: b73ab83 25,830,758〜25,831,029 → 23,385,898〜23,386,594（-2,445K。(1) -2,417K、(2) -28K）。fib / tak / gcd / nested_loop / Optcarrot の命令数は各 -2.4〜2.5M（起動の分だけ）、Optcarrot の checksum は 59662 のまま。
- [x] （synerr-1 2026-12-16、deepnest-1 の報告）1 行に多数の構文エラーがある長いソース（`eval("v" + " == v" * 40000)`、`"if v; " * 33333`）の SyntaxError で 4 GB 超の OOM（CRuby master は 0.07 s・5.5 MB）: 原因は vendor の prism 2.0.0.rc1 の `errors_format.c`（CRuby master は prism 2.3.0）。エラーごとに桁の位置まで空白を並べる（出力が行の長さ × エラー数で二次。n = 400 で 632,899 byte、CRuby は 56,059 byte）うえ、エラーごとに行全体の UTF-8 検査をしていた（CPU も二次）。2.3.0 の窓の形式（80 桁の窓ごとに行を表示し直す、検査は行ごとに 1 回）を vendor の `errors_format.c` に写した（この 1 ファイルだけ。prism の他の部分は rc1 のまま）。n = 400 / 4000 / 40000 の message が CRuby master と byte 単位で一致、40000 は 5,592,634 byte・0.13 s・53 MB。test: `syntax_error_long_line`
- [x] （stress-3 2026-12-16、STRESS の上限（120 s）の際にいる 2 本）`string_scanner.rb`: 原因は `StringScanner#__do` の `@@anchored[re]` が、Regexp の `hash` / `eql?` が同じ source・flags でも一致しない（`/x/.hash == /x/.hash` が false、CRuby は true）ため毎回新しいキーを足し、`scan(/\w+ /)` 1 回ごとに 2 object が生き残っていたこと（line 47 `t(:big)`、20000 回の scan で live が増え、GC 1 回ごとのコピーが 2 乗）。`key_hash` / `key_eql` に Regexp（source と flags）を足した。STRESS: n=8000 の scan が 19 s → 0.13 s（live 16041 → 41 objects）、`string_scanner.rb` 全体は STRESS で 104〜118 s → 0.85 s（負荷 約 10、出力は通常と cmp 一致）。`cov_enum114_1130.rb`: 通常 0.3 s・STRESS 106 s（load 7）〜348 s（load 28）は、`Enumerator#next` / `peek` で止めたままの Fiber が回収されず（docs/gc.md の「やらないこと」）1 つ約 7 object 残り、live が 41,000 object になって GC 239,000 回のたびにコピーするため。CRuby は `GC.stress = true` で 600 s かけて 4630 行中 2492 行。`tools/known-hangs-stress.list` へ（理由付き）。`Enumerator::Product` の `next` / `peek` 系が TypeError で止まっていた件は、Product と Chain で `undef_method`（CRuby は NoMethodError）、行数 3196 → 4604（CRuby 4630）。
- [x] （lazy-2 2026-12-16、fix-28 の続き）`instance_methods` 系・`methods` 系・`singleton_methods` は最初の呼び出しで ext.rb を読み（vm.rs `load_ext_all`）、`public/private/protected_method_defined?`・`method_defined?(name, false)`・`method`・`instance_method` は ext.rb の定義する名前を引いて見つからないときに読む。ext.rb の `exit` / `exit!` / `abort` / `sleep` / `catch` / `throw` / `printf` / `putc` / `Hash` は public だった（actual）のを private の module_function（expected、CRuby）に。テスト `lazy_reflect_*`（7 本、.expected は CRuby master）。起動 25,757,635 命令（増えず）。
- [x] fix-18 の起動の増え（2026-12-11、fix-19）: fix-18 が prelude に足した File::Constants・Kernel#Float・at_exit・Array#values_at・Enumerator#with_object・Enumerable#collect_concat で、`p 1` の起動が 26.69M → 29.38M 命令（instructions:u）。prelude は毎回 parse・compile されるため。File::Constants は File / IO の scope で最初に引いたとき（vm.rs `lazy_file_const`）、Float は kfloat.rb、他は late.rb に出し、Rust の stub が最初の呼び出しで読んで呼び直す（Rational と同じ型）。起動 26.37M（3 回とも ±1K）。あわせて `MatchData#values_at`（late.rb）。
- [x] （lead 2026-12-10、saruby の lead session からの共有の (a)）opt-8 の `enter_block_fast` で本体が書き換えて次の回に残る欄: 引数なしの `private` / `module_function` をブロックの中で呼ぶ場合（class 本体の `each` / `times` / 自前の yield、途中の回だけで呼ぶ）と、ブロックのローカル（`y = x if ...`、`||=`、`defined?`、多重の引数、lambda に捕まえた変数）を、garuby の素・`GARUBY_NO_OPT=1 GARUBY_GC_STRESS=1`・CRuby master で比べて全部一致（scratch のスクリプト）。`$~` は garuby ではもとから Fiber ごと（todo の Regexp の項、re-1 の残り）で、frame の欄が無いので当たらない
- [x] bench-o7（2026-12-10、`~/ruby/src/trials/2026-12-10-garuby-opt7-sp4/`、n = 5 の中央値と範囲、素の build）: Optcarrot fps ra-1 e459cef 56.75（56.11–57.01）→ opt-7 52f2dc1 64.18（62.61–64.23）、CRuby master d15bd43be5 53.98（53.41–54.44）で範囲は離れる。fib 0.511（CRuby 0.657）、tak 1.601（2.013）、gcd 0.443（0.766）、while 0.326（0.593）。while は ra-1 0.281 より +16 %（命令数は同じ、cycles 1.43G → 1.66G）で、並びの揺れと見て todo の while の項に足した（未確認）
- [x] ra-1 のマージ（2026-12-10、e459cef）: lead が master e291063 と ra-1 03b8710 の binary を同じ時点の rubyharness で続けて流した。make test は cov・syntax が同じ、hand の差は CRuby 側の timeout（REF_TIMEOUT）で数えられなかった cov_branch16_1128・cov_branch26_1128 の分で、この 2 つは単独で旧と新の出力が同じ。STRESS は timeout 7 → 5（cov_enum114・kfail55 が通った）、新しい失敗なし。sp4（`~/ruby/src/trials/2026-12-10-garuby-ra1-sp4/`）: Optcarrot 416fa61 54.63 → ra-1 56.81 fps（56.40–56.99）、CRuby master 53.88（53.54–54.35）、並び 2 通りで同じ傾向。fib 0.524・tak 1.666・while 0.281・gcd 0.439（CRuby 0.661・2.015・0.598・0.778）
- [x] ra-1（2026-12-10、`~/ruby/src/trials/2026-12-10-garuby-ra1/`、user 2026-12-10 合意「打倒 CRuby」の次の段）: レジスタ割り当て（design.md 6.6）。`lower` が SSA の liveness・干渉・block 引数の coalescing・greedy で値にレジスタを割り当てる（self・自前の環境は専用、entry の parameter は固定）。命令数（min of 3）: fib −2.34 %、tak −10.33 %、gcd −3.52 %、while −25.68 %、空の while −18.78 %、call0 −5.22 %、call1 −5.05 %、ivar −10.01 %、times −2.31 %、each −1.41 %、Optcarrot −f 180 −4.24 %（62.88G → 60.22G、checksum 59662）。フレーム: fib 14 → 4、tak 18 → 7、while の `<main>` 11 → 4。Optcarrot で実行した `move` 48.1M → 0。comp-1 の残りの「phi の copy をまとめる本当の方法」もこれで済み。融合した比較の後の `branch` は slow path（`opt_send` の戻り先）が通る（dead ではない）。
- [x] disp-1 の sp4（2026-12-10、`~/ruby/src/trials/2026-12-10-garuby-disp1/`、n = 5 の中央値と範囲）: master ffbfa10 の Optcarrot fps は並び 3 通りで 55.17（54.91–55.28）/ 54.97（54.49–55.35）/ 55.08（53.26–55.49）、同じ場の CRuby master 54.07（53.62–54.62）。素の build では範囲も離れて CRuby を上回った。並びによる揺れは Optcarrot では 0.4 %、while では 9.7 %
- [x] bench-c3（2026-12-10）: sp4（`~/ruby/src/trials/2026-12-10-garuby-call3-sp4/`、n = 5 の中央値と範囲）。Optcarrot fps: be55e67 52.38 → a9b22dd 54.67（53.92–54.74）、CRuby master d15bd43be5 54.71（53.29–55.21）で並んだ（25 組中 CRuby が上 16）。fib 0.560（CRuby 0.656）、tak 1.790（2.038）、gcd 0.503（0.769）。while は 0.392 → 0.483（+23 %、範囲は離れる。CRuby 0.571）で、命令数は変わっていないので cycles の問題（todo）
- [x] bench-c2（2026-12-10）: sp4（`~/ruby/src/trials/2026-12-10-garuby-comp2-sp4/`、n = 5 の中央値と範囲）。Optcarrot fps: 890830e 44.87 → be55e67 52.37（51.71–52.44）、CRuby master d15bd43be5 54.04（51.19–55.00、5 回中 4 回が garuby の全部より上）。fib 0.584（CRuby 0.663）、tak 1.871（1.994）、while 0.392（0.625）、gcd 0.504（0.764）で、この 4 本は CRuby より速い
- [x] （fix-14 2026-12-10、tmpdir を使うファイルの止まり）`File.write` / `File.binwrite`（`mode: "a"` と省略だけ、書いたバイト数を返す）と `File.read`（`binread` と同じ。どちらも fileext.rb、最初の呼び出しで読む）、`Thread.report_on_exception` / `=`（フラグだけ、スレッドは無い）、`String#[]` / `slice` の Regexp（`[/re/]` と `[/re/, n_or_name]`、`$~` を設定。`Regexp#match` と `MatchData#[]` に委譲）。テスト `file_write_read`・`string_aref_regexp`（.expected は CRuby master）。起動 +3.0K 命令（Thread の singleton 2 つ、16,222,428 → 16,225,455）。why.rb（t/hand + t/syntax 2978 本）の ok 1060 → 1080。
- [x] bench-c1（2026-12-10）: sp4 の時間（`~/ruby/src/trials/2026-12-10-garuby-call1-sp4/`、n = 5 の中央値）。Optcarrot fps: 558de57 30.26 → opt-1 7126a7f 39.33 → call-1 後の 890830e 45.26、CRuby master d15bd43be5 54.10。fib 0.911 → 0.948 → 0.717（CRuby 0.658）、tak 2.948 → 2.944 → 2.225（CRuby 2.003）、while は 3 つとも差なし（約 0.50、CRuby 0.551）、gcd 約 0.51（CRuby 0.735）
- [x] （fix-12 2026-12-10、sub-1 / lazy-1 / cmp-1 の残りの一部）`gsub!` / `gsub` のブロックが受け手の長さを変えたら RuntimeError "string modified"（non-bang `sub` は CRuby も複製で動くので無し）、`sub` / `gsub` の引数（パターン・置換）の `to_str` の暗黙の変換。`Lazy#to_enum` / `enum_for` が Lazy を返す（CRuby の `_enumerable_<meth>` の別名、引数と size のブロック付き。`eager` は Kernel の `to_enum` を呼ぶ）。`Enumerable#minmax` を Rust にし（CRuby の pairwise の順で "Integer with nil" など。`to_a` してから走る）、prelude の版を消した（起動 -53K 命令）。`Comparable#clamp` の Range でない 1 引数は TypeError、排他的な Range は ArgumentError（`__clamp_range` を Rust に）。tests/rb の `sub_modified_to_str`・`lazy_to_enum_minmax_clamp`
- [x] （fix-11 2026-12-10、small-2 / cmp-1 / small-4 の残りの builtin 部分）`Hash#eql?`（値も `eql?`、再帰ガード付き）と `Hash#hash`（順序によらない。Hash を key にして引ける）、`nil.to_f`、`Kernel.String` / `Kernel.Integer` / `Kernel.Array` を module_function（`Kernel.String(3)`）。`Array#min` / `max` / `minmax` を Rust にし（`best <=> v`、Object が絡むときは CRuby master の文面の順）、`[1, nil].min` が "Integer with nil"。`nil.to_a` は既にあった。テスト `builtin_leftovers_1210`。起動 16,420.3K → 16,427.0K 命令（+6.7K）。small-4 の 2 本は既に通っていた
- [x] （bi-tf 2026-12-10、opt-1 のテストで見つけた builtin の穴）`TrueClass` / `FalseClass` / `NilClass` の `&` `|` `^`（Rust の builtin 9 つ、任意の object を真偽で見る。`true & false` などが NoMethodError だった）。`Integer#&` `|` `^` の TypeError の文面を CRuby に合わせた（Float は flonum でも heap でも inspect して「1.5 can't be coerced into Integer」、expected。actual は「Float can't …」）。テスト `bool_bitops.rb`（master と一致）。起動の命令数 16,430K → 16,427K（min of 3、増えていない）
- [x] opt-3（2026-12-10）: opt-1 の関門と sp4 の時間（`~/ruby/src/trials/2026-12-09-garuby-opt1-sp4/`）。`make test` PASS 122054 → 122103、STRESS 117948 → 117997、新しい失敗なし、unsafe 29。sp4（n = 5 の中央値）: Optcarrot 31.40 → 39.23 fps、fib 0.920 → 0.948 s、tak / while / gcd は差なし。user 2026-12-10「いいよ」でマージ（7126a7f）
- [x] （opt-1 2026-12-09、Optcarrot の目標）`opt_aref` / `opt_aset` / `opt_ltlt` / `opt_and` / `opt_or`（YARV の名前）を足し、Array / Integer の速い経路を持つ（ocprof-1: Array#[] 44.3M・Array#<< 13.6M・Integer#& 8.0M・Integer#| 6.2M・Array#[]= 2.2M 回 / 180 フレーム）。ac65963。速い経路は Array（クラスがちょうど Array）と Fixnum の添字、`&` / `|` は Fixnum 同士で、`Vm::redefined` の Array / Integer の bit が立っていないときだけ。`opt_aset` は値を定義しない（式の値は代入した値）。`--no-opt` は全部 send。命令数（開発機、3 回の最小）: Optcarrot −f 180 107.32G → 88.28G（−17.7 %）、1 回の `a[1]` 371 → 79・`i & 1` 317 → 57・`a[1] = i` 412 → 190・`a << i; a.pop` 774 → 489。テスト tests/rb/opt_aref_aset（再定義・呼ばれた後の再定義・alias で戻す・prepend・サブクラス・特異メソッド・private・method_missing・範囲外・負・Range・Float）と tests/error/opt_aset_error。Array#[]= の添字が `to_int` を通るように（Float の添字）。関門の残りと fib / tak +2.4 % は todo
- [x] bench-iv1（2026-12-09）: ivar-1 の sp4 の時間（`~/ruby/src/trials/2026-12-09-garuby-ivar1-sp4/`、n = 5 の中央値）。Optcarrot fps: c8471b4 16.33 → 54e772b 31.73、CRuby master d15bd43be5 53.87。fib 0.903 → 0.923（範囲が重なる）、tak 3.031 → 2.933（ほぼ触れる）、gcd 0.513 → 0.514、while 0.437 → 0.494（遅くなった、todo に残した）
- [x] ocprof-1（2026-12-09、Optcarrot の目標）: 命令・メソッドの頻度と 1 操作の命令数、sp4 の fps。`~/ruby/src/trials/2026-12-09-garuby-optcarrot-profile/`。sp4 の fps（n = 5）: garuby 863ad83 中央値 16.31（16.24–16.49）、CRuby master c1585c5370 60.56（60.26–62.58）。命令数 / フレーム（開発機）: garuby 1,093.6M、CRuby 313.6M。ivar の読み 1 回で平均 25.6 個を探す。計数の patch は merge しない（trials に置いた）
- [x] （hit-1 2026-12-09、todo「新しく timeout する 3 本」の 2 本）`hand/cov_itmut342_1201.rb`・`hand/fix24_clamp_set_1201.rb`: 反復中の Hash / Set への新しいキーの追加が止まらなかった。Hash に反復の深さ（CRuby の iter_lev、`RHash::iter_lev`。写しは 0）を入れ、`each` / `each_pair` / `each_key` / `each_value` / `to_h { }` と隠しの `__iter { }` が上げ下げする（break・throw・例外はどれも Rust の `Err` で戻るので、run と呼び出しの経路には触っていない）。挿入（`hash_set`）は新しいキーのときだけ見て `RuntimeError "can't add a new key into hash during iteration"`、Set は「can't add a new item into set during iteration」（`__set_add`）/ `merge` は「cannot add to set during iteration」/ `replace`・`map!` は「cannot replace set during iteration」/ `reset` は「reset during iteration」。`compare_by_identity`（「compare_by_identity during iteration」）、`Hash#rehash` を足した（「rehash during iteration」）。prelude: `Hash#select` / `reject` / `transform_values` は CRuby と同じく写しの上で回す、`delete_if` / `keep_if` は `each` で回す、`Hash#sort_by` / `min_by` / `max_by` の上書きを消して Enumerable のものに（ブロックが `[k, v]` を 1 つで受けるのも CRuby と同じになった。それまで `min_by { |x| }` の x はキーだった）、`Enumerable#find_all`（`select` の alias）。`fix24_clamp_set_1201` は master と出力が一致。テスト `hash_iter_lev.rb`。起動 16,796K → 16,392K（Hash の 3 メソッドを消した分）。`make test CAT=hash` の PASS 2108 → 2263、`CAT=set` 164 → 167。命令数（3 回とも同じ値）: 新しいキーの `h[i] = i` 30 万回 +3.1M（1 回約 10）、既存のキーは変わらず、要素 1 つの `h.each { }` 30 万回 +11M（1 回約 37、`hash_mut` 2 回）。
- [x] （fix-10 2026-12-09）Proc / Method の `>>` / `<<` / `curry` の起動時の def 6 つを、それぞれの `method_missing` 1 つにまとめた（最初の呼び出しで procext.rb を読む。`proc_ext_lazy`）。`Method#source_location` / `UnboundMethod#source_location`（def の `[file, line]`、builtin は nil。`method_source_location`）。起動 16,808.3K → 16,797.6K。
- [x] fix-8（2026-12-09）: `Data` の `frozen?`（常に true）と `instance_variables`（`@__v` を隠す）、`(1..2**40).min(2)` 系の master との一致を確認しテスト化（`data_frozen_ivars.rb`、`range_nbest_huge.rb`）

- [x] （fix-7 2026-12-09）misc-1 の残り・struct-1 の残り・core-23 の残りの一部: `capitalize` の先頭が titlecase（`"ǆ".capitalize` → "ǅ"、`ß` → "Ss"、builtins.rs `title_case`）、keyword_init でない・ある Struct の Integer キー（`S.new(0 => 1)` は添字扱い、struct.rb）、Struct / Data の `initialize` の「wrong number of arguments」は master で既に CRuby と同じ。tests/rb/fix7_misc。
- [x] （fix-6 2026-12-09）捕まらなかった例外の複数行 message で `(Class)` を 1 行目の後に（main.rs。CRuby と stderr 一致、tests/error/multiline_message）。struct-1 の残り: 名前の無いクラスの NoMethodError の文面が、定数に入った後でも空だった（`whom` が遅延の名前付けを見ていなかった、vm.rs `find_anon_name`、tests/rb/anon_class_nomethod）。`Hash#to_h` のブロック・`Array#dig` の TypeError・`Array#eql?` のユーザの `eql?` は master で既に CRuby と同じ（確認済み）。
- [x] （fix-5 2026-12-06、todo「新しく timeout する 3 本」の 1 本）`(1..).to_set` / `(1...).to_set` が終わらずメモリを食う件: `Range#to_set`（`set.rb`）が終端の無い Range に block・引数が無いとき `RangeError "cannot convert endless range to a set"`（master と同じ文言）。
- [x] **user 依頼（2026-11-30 10:5x JST）** `[P1]`: 「2 は、もうちょっと待とうか」（lead の問い「設計の作業（文字列の `eval` など）を opus で進めてよいか」への返事）。user が言うまで opus の agent は起こさない — 2026-12-06 user「Opus つかっていいよ」で解除（todo の user 依頼 2026-12-06）
- [x] （fx-2 2026-12-06、tmpdir の止まり 91 本を `Tmpname.create` から先へ。残りは todo「tmpdir を読むファイルの残り」）`String.try_convert` / `String#delete`（`tr` の集合）/ `String#unpack1`（整数の指示子だけ）/ `Random.urandom` / `$$` / 最小の `Time`（`timeext.rb`、UTC 固定、最初の `Time.now` / `Time.at` で読む）/ `Dir.mkdir` / `Dir.rmdir`（`dirext.rb`、最初の呼び出しで読む）/ `File.path` / `File.join` / `File.dirname`（`fileext.rb`）。`File.method_missing` の読み込みを `lazy_load` に共通化。起動 16,779.4K → 16,794.1K（+14.7K、+0.09 %）。`CAT=file` の PASS 15 → 35、`CAT=time` 0 → 18、`CAT=string` 279 → 280
- [x] （fx-3 2026-12-06）`Dir.mktmpdir { }` が自分のディレクトリを消す: `FileUtils.remove_entry` の経路 `File.lstat`（`Stat#symlink?`）/ `File.unlink`（fileext.rb）、`Dir.children`（dirext.rb、`__dir_children` は Rust）、`String#encoding`（nil、dirext.rb）。Time / Dir / Random は最初の参照（定数の参照・`class Dir` の再オープン・`defined?`・`const_get` / `const_defined?` / `constants`）で作る（`Vm::lazy_names`）。テスト: tmpdir_basic（消えたことの確認を追加）、lazy_core_classes / lazy_core_classes2。
- [x] （sio-1 2026-12-06、最小の StringIO。残りは todo「StringIO の残り」）`require "stringio"` で `StringIO`（`stringio.rb`、`require.rs` の `EMBEDDED`、起動に何も足さない）: `new`（文字列・mode r/w/a/+）/ `open` / `string` / `string=` / `pos` / `seek` / `rewind` / `eof?` / `size` / `close*` / `truncate` / `write` / `<<` / `print` / `puts` / `printf` / `putc` / `read` / `gets`（sep・limit・chomp:・段落）/ `each_line` / `readlines` / `getc` / `getbyte` / `ungetc` / `each_char` / `each_byte` / `lineno`。`Kernel#puts` / `print` / `p` と `Warning.warn` が、`$stdout` / `$stderr` が自前の IO でないとき write 系を呼ぶ（`$stdout = StringIO.new` の捕獲。`builtins.rs` の `redirected`。GC は物を動かすので send の直前に読み直す）。テスト `stringio.rb`（master と同じ出力）。起動 16,928,860 → 16,928,108 命令。t/hand の PASS 行: stringio 0→30、warn 7→23、small 39→49、undef 31→42、fix 590→620、inspect 61→62、他（io marshal zlib gem psych process dir toplevel special）は同じ。
- [x] （fix-4 2026-11-30、first-stop の 4 件 + 起動の改善。残りと集計は todo「fix-4 の残り」）(1) 起動: シンボル表と `methods` / `visibility` の表を FxHash に（`insn.rs`）。起動 18,003,193 → 16,743,234 命令（−1.26M）。 (2) `String#chomp` / `chomp!` / `chop` / `chop!` / `strip` / `lstrip` / `rstrip` と `!` 版（`strings.rs`。chomp の引数は `to_str`、"" は段落、"\n" は \r\n / \r も。文字選択の引数は NotImplementedError）。テスト `string_chomp_chop_strip.rb`。 (3) `ENV`（`env.rs` + `env.rb`、最初の呼び出しで読む。起動の環境の写し）。テスト `env_minimal.rb`。 (4) `Module#class_variable_get` / `class_variable_set` / `class_variable_defined?` / `class_variables` / `remove_class_variable`（`cvar.rs`、特異クラスは自分の表のあとに付いている先のクラスを見る）。テスト `class_variable_reflection.rb`。 (5) `Module#deprecate_constant`（`const_get` と `remove_const` の警告は CRuby と同じ、構文上の参照は `Warning[:deprecated]` が true のとき NotImplementedError）。テスト `deprecate_constant.rb`。t/hand: PASS 30138 → 48728、CRASH 0。`Module#ruby2_keywords` は呼び出しの経路に触るので入れていない。
- [x] （fix-3 2026-11-30、first-stop の 3 件。残りは todo「fix-3 の残り」）(1) `$stdout` / `$stderr` / `STDOUT` / `STDERR` が最小の IO のオブジェクト（`stdio.rs`）: `sync` / `sync=` / `fileno` / `flush` / `write` / `<<` / `print` / `puts` / `inspect`。出力は `Kernel#puts` と同じ経路（stdout は `vm.out`、stderr は flush してから）。起動で定義するのは `IO#method_missing` と `respond_to_missing?` の 2 つだけで、IO の最初の呼び出しが 9 つを定義して stub を消し、呼び直す（メソッド 1 つが起動で約 1.2K 命令かかるため）。`$stdout = x` の代入は従来どおり型を見ない。`Kernel#puts` は `$stdout` を通らないまま。テスト `tests/rb/stdio_objects.rb`・`stdio_lazy.rb`。 (2) `Class#dup` / `Module#dup` / `clone`（`builtins.rs` の `dup_class`、rb_mod_init_copy）: 名前の無い新しいクラスに、同じ superclass・include・prepend・メソッド（特異クラスのメソッドも。持ち主は新しいクラスに付け替え、可視性も）・定数（`const_set` の「previous definition」の位置も）・クラス変数・クラスのインスタンス変数・private 定数を写し、`initialize_copy` を呼ぶ。特異クラスの dup は TypeError「can't copy singleton class」。テスト `tests/rb/class_dup.rb`。 (3) `Module#private_constant` / `public_constant`: `A::B` と `defined?(A::B)` が private の定数に NameError「private constant A::B referenced」（`name` と `receiver`、持ち主で言う）/ nil、`Module#constants` から外れる。字句スコープの中の参照と `const_get` は従来どおり通る（CRuby も）。持ち主に無い名前は NameError「constant A::X not defined」。`public_constant` は最初の `private_constant` の呼び出しで定義（起動の命令数のため。その前に呼ぶと NoMethodError）。private の名前は `ConstTable` が持つ。テスト `tests/rb/private_constant.rb`。
- [x] （fix-2 2026-11-30、first-stop の 6 グループ。残りと集計は todo「fix-2 の残り」）(1) 整数の引数を `to_int` で変換（`builtins.rs` の `int_at`）: Array の `at` / `[]` / `fetch` / `first` / `last` / `insert` / `rotate` / `rotate!` / `flatten` / `slice!` / `delete_at`、String の `[]` / `slice` / `ljust` / `rjust` / `center` / `to_i`。`Array#fetch` のブロック、`Array#insert` の IndexError。テスト `to_int_args.rb`。(2) `Kernel#__method__`（`method_name_kernel.rb`）。(3) `Kernel#catch` / `throw` と `UncaughtThrowError`（`catch.rb` を最初の呼び出しで読む（lead 2026-11-30: マージの前に revert した。`throw` を例外 `UncaughtThrowError::Signal` で運ぶので、`catch` と `throw` の間の `rescue Exception` が捕まえてしまう: `catch(:x) { begin; throw :x, 1; rescue Exception; end; 2 }` が CRuby は 1、これは 2。本物は例外でない非局所脱出が要る = VM と呼び出しの経路の作業、todo の fix-2 の項）、`catch_throw_kernel.rb`）。(4) `String#lines` / `each_line` / `chars` / `each_char` / `replace` / `b`（`strings.rs`）、`Array#rindex`、`Enumerable#grep` / `grep_v`（`string_lines_chars.rb`）。(5) `Array.new(array)`（`to_ary` も）・`Array.new` の引数の数・`Kernel#Array`（`array_new_copy_kernel.rb`）。(6) `Hash#shift`（`#hash` を呼ばない）、`Kernel#instance_variables` / `instance_variable_defined?`（`hash_shift_ivars.rb`）。prelude の `collect` / `filter` / `detect` / `Hash#filter` は委譲に縮めた（`enum_alias_delegates.rb`、起動 −250K）。

- [x] （fix-1 2026-11-30、first-stop の 4 件）`Enumerable#take` / `drop` / `each_slice` / `each_cons` が `to_int` で n を変換（TypeError、負は ArgumentError「attempt to take negative size」など）、`Hash#update` / `merge` / `merge!` が `to_hash` で変換（TypeError「no implicit conversion of X into Hash」）、`find_index` をブロックも引数も無しで呼ぶと Enumerator、`Integer#chr`（1 バイト）。Kernel の隠し private `__conv(x, kind)`。`Enumerable#inject` / `reduce` を縮めて起動は master より −167K 命令。テスト `tests/rb/enum_implicit_conv.rb`。

- [x] （syn-2 の残り の一部、syn-4 2026-11-30）`Module.nesting`（呼び出し元の字句スコープ。`class_eval { }` のブロックでは変わらず、`class << self` の中は特異クラス込み）、`Kernel#binding`（受け手なしの呼び出しだけ: `local_variable_get/set/defined?`・`local_variables`・`receiver`・`source_location`。`binding` を含む関数は全ローカルを環境に置き、呼び出しの前に環境と名前表を隠しグローバルに置く。`binding.rb` などの `eval` 以外の所が通る: op_send_link_break_1124・nesting_namespace が通った）、`def m(**nil)`（`parameters` が `[[:nokey]]`、キーワードを渡すと ArgumentError「no keywords accepted」、`arity`、`params_nokey.rb`）。テスト `tests/rb/module_nesting.rb`・`binding_locals.rb`・`params_nokey.rb`。t/hand の PASS 26497 → 26557。
- [x] （syn-1（2026-11-30）の残り の一部、merge 7c44cb4）`rescue => @iv / $g / Const / a.b / a[i]`（`assign_target` を使う、481cd58）、フリップフロップ（隠しローカルが method の環境にあり、ブロックから共有、19cac7b）、`BEGIN { }`（トップレベルで先に実行、a910dd3）。
- [x] （syn-2 の残り の cov_fn99_1130、syn-3 2026-11-30）パラメータの既定値（`def f(a: (b = 3; ->{ b }))`・`def f(a = (b = 1; [1].map { b }))`）の中のブロックが捕まえる変数が、環境に入らず compile.rs の `var_in` で panic。`captured` が既定値も見る。テスト `tests/rb/param_default_blocks.rb`。
- [x] （syn-3 2026-11-30）t/hand の panic `fix3_aseq_big_1129.rb`: `Range#size` / `count` の結果が Fixnum を超えると `unwrap` で panic → NotImplementedError（Bignum が無い）。テスト `tests/rb/range_size_bignum.rb`。
- [x] （struct-1 の残り の一部、syn-2 2026-11-30）`a, b = *obj`・`[*obj]`・`f(*obj)`・`case/when *obj` が Array でないものの `to_a` を呼ぶ（nil を返せば `[obj]`、Array 以外は TypeError「can't convert X into Array (X#to_a gives Y)」）。vm.rs の `splat_to_a`、テスト `tests/rb/splat_to_a.rb`。
- [x] （refl-1 の残り の一部、syn-2 2026-11-30）`Proc#parameters`（`lambda:` 付き）と、`define_method` のブロックの `Method#parameters`。コンパイラが prelude 以外のブロックの signature を `sigs` に持つ。テスト `tests/rb/proc_parameters.rb`。
- [x] **user 依頼（2026-11-30 10:5x JST）**「性能評価を sp4 で出来る範囲でやってくれる？」: lead が sp4 で 01:53–02:00 UTC に測った（`~/ruby/src/trials/2026-11-30-garuby-sp4-perf/README.md`）。garuby 8ae61c8・11-28 の版・11-26 の版・CRuby の interp / YJIT / ZJIT、micro 5 本 × 10 回と Optcarrot `-f 180` × 5 回。結果は todo の「fib / tak が 11-26 の版より遅い」の項。
- [x] **user 依頼（2026-11-30 10:5x JST）**「1 は ok」（lead の問い「`Float::INFINITY`（と `NAN` / `MAX`）を足してよいですか？」への返事）: 3 つの定数を float.rs の `define` に足した（lead、テスト `tests/rb/float_consts.rb`、起動 18.14M 命令 ≒ 前と同じ）。`Float::INFINITY` を使う t/hand のファイルの次の止まりどころは Float の端の Range（14 本、todo の fl-1 の項）。
- [x] （groom-3 の「要確認（stale?）」13 か所、2026-11-30 lead が 03b72e0 の garuby で実行して確かめた）todo から消した、もう入っていたもの: `Numeric` の `Comparable` と `Integer#between?`（core-23・small-4）、`Class#subclasses`（struct-1・data-1）、`Kernel#String`・`NilClass#to_i`・`Enumerator#lazy`（struct-1・enum-1）、`String#sub` / `gsub`・`Set`（data-1・core-9）、`String#swapcase` と `downcase!` / `upcase!` / `capitalize!` / `swapcase!`（misc-1）、`Module#remove_const`（refl-1）、`private_method_defined?`（core-15）、ブロック付き `Enumerator.new`（oc-2・`fiber_pool_reuse` の項）、`Data`・`Integer < Numeric`（パターンのファイルの項）。core-23 の why.rb の次の候補の一覧は古いので消した。残したもの: `StringIO`（NameError のまま）、`detailed_message`（NoMethodError のまま）、`set_global_checked` の行番号は vm.rs:1790 に直した。
- [x] （core-10 の残り の一部）`Exception#backtrace_locations`（8 ファイル）、終わりの無い Range の `first(n)`、`Integer#positive?`・`Module#methods`（85 の fileutils）、`$x = v` が毎回 `set_global_checked` を通り、変数名の `String` を作って照合する（グローバル変数を多く書く負荷で遅い、未計測）。`SUPER_SKIP_SHIFT` = 8 はフレームの flags（いまは 16 まで）と重ならないことを compile 時に検査していない。 確認 2026-11-29: master と garuby の出力が一致: `begin; raise; rescue => e; e.backtrace_locations.class; end`、`[1.positive?, -1.negative?, 1.5.positive?]`、`Object.new.methods.class`、`(1..).first(3)`。`$x = v` の名前の String と `SUPER_SKIP_SHIFT` の検査は d93f28e（merge core-12）で、vm.rs:144 に `const _: () = assert!(...)`。
- [x] （core-21 の残り の一部）新しい TIMEOUT `range_min_super_bt_label_1019`（終わりの無い Range の `max` / `min` にブロック） 確認 2026-11-29: rubyharness t/hand/range_min_super_bt_label_1019.rb を garuby で走らせると 0.04 s で `undefined method 'set_temporary_name'`（NoMethodError）で止まり、timeout でない（20 s の上限内）。CRuby は完走。1551446（core-22）。
- [x] （core-17 の残り の一部）`set_backtrace` に Location の Array を渡すと TypeError（CRuby は受ける、`exception_backtrace_from_locations.rb`） 確認 2026-11-29: `e2.set_backtrace(e.backtrace_locations)` の `[e2.backtrace.class, e2.backtrace_locations.class]` が master と同じ（スニペット a5）。929f4aa（core-18）。
- [x] （core-15 の残り の一部）`Warning.__cat_warn` は `Method#parameters` が無いので、プログラムの `warn(msg)` が `category:` を取らないことを ArgumentError の文面で見分けて呼び直している（壊れやすい）、`Method#parameters` が無い（`StringIO` / `Method#parameters` / `private_method_defined?` が無い の一部）、**起動の費用がまた増えた**: 空のスクリプト 18.2M → 19.6M 命令（+7.6 %）。core-14 と合わせて 17.3M → 19.6M（+13 %）。prelude の `Warning.__puts` などを Rust に移せば減る（agent の案） 確認 2026-11-29: `def mm(a, b = 1, *c, d:, e: 2, **f, &g)` の `method(:mm).parameters` が master と同じ（a10）。`__cat_warn` は 3a74cd3（merge core-20）で `Warning.warn` の arity を見る形になり crates に無い。起動の費用は done.md の core-16（空のスクリプト 19.6M → 17.30M 命令）、これは読んだだけで再測定していない。
- [x] （core-22 の残り の一部）`Numeric` が無い 確認 2026-11-29: `[Integer.superclass, Float.superclass, Numeric.superclass]` が master と同じ（a9）。108bbb1（core-23）。
- [x] （core-8 の残り の一部）`extended` hook と `prepend`（21 ファイル）、特別なグローバル変数の型検査（`$stdout = 1`、`$/ = 3` の TypeError）・`global_variables`・`English`、定数の `already initialized constant` の警告と `shareable_constant_value` で freeze しない 確認 2026-11-29: スニペットが master と一致: `extend` + `extended` hook（a16, a18）、`prepend`（a17）、`global_variables.include?(:$stdout)`（a7）、`$/ = 3` の TypeError（d2）、`require "English"; $ERROR_INFO`（d3）、`$VERBOSE = false; CR1 = 1; CR1 = 2` の警告（c23 / t4）。b2e5526・fe2846d・983875e。`$stdout = 1` の型検査は除く（未済）。
- [x] （core-9 の残り の一部）`method_added` hook を呼ばない、特異クラスの特異クラスは NotImplementedError、`Symbol#<=>`、`BasicObject#__id__`、`set_backtrace` / `backtrace_locations` 確認 2026-11-29: スニペットが master と一致: `method_added`（a11）、`o.singleton_class.singleton_class.class`（a14）、`[:a <=> :b, 1.__id__.class]`（a12）、`set_backtrace` / `backtrace_locations`（a1, a5）。983875e・929f4aa・7c0d870。
- [x] （rbc-1 の残り の一部）`RUBY_VERSION` / `RUBY_ENGINE` などの定数が無い 確認 2026-11-29: `[RUBY_VERSION.class, RUBY_ENGINE.class, RUBY_PLATFORM.class]` が master と同じ（a15）。fe2846d（core-9）。
- [x] （core-9 のマージで lead の m20 が新しく timeout した 2 つ の一部）`super_duplicate_module.rb` は素でも `W#initialize` の `super` が自分を呼び続けて SystemStackError（同じモジュールが ancestors に 2 回あるとき、`super` が最初の出現の後から探す。CRuby は iclass ごと。prepend が入って届くようになった。core-10 の項目 1 に渡した）。 確認 2026-11-29: rubyharness t/hand/super_duplicate_module.rb を garuby で素と `GARUBY_GC_STRESS=1` で走らせて、どちらも rc=0・約 0.03 s、出力は master と同じ（STRESS は先頭に banner 1 行）。983875e（core-10）。
- [x] `[P2][M][推定]` Optcarrot を JIT なしで動かす。docs/optcarrot.md 4 節の分類で: 要確認（stale?）: oc-3（26be0d1）で Optcarrot は素のまま `-f 180` が checksum 59662 で動く（done.md）。下の子項目は bi-1 の残りだけが open 確認 2026-11-29: garuby は `bin/optcarrot --benchmark -f 20 examples/Lan_Master.nes` を素のまま走らせて checksum 38895、CRuby master も同じ 38895（fps は garuby 10.3、master 40.2、負荷のある開発機で参考値）。`Struct.new(:a, :b).new(1, 2).to_a` が master と同じ（a19）。26be0d1（oc-3）。子項目は todo.md に残す。
- [x] （bi-1 の残り の一部）`step` のブロックなし（Enumerator が要る）、`include` したモジュールが取り込んだモジュールを祖先に含めない（`const_get` の中だけ探す）、循環した `include` を拒まない 確認 2026-11-29: スニペットが master と一致: `1.step(10, 3)` はブロックなしで Enumerator を返す（クラスは ArithmeticSequence と違う、a20）、`IC.ancestors.take(3)`（a21）、`CI1.include(CI2)` の循環（c34）。74542a6（oc-2）・983875e（core-10）。
- [x] （fl-1 の残り の一部）`round(n)` 確認 2026-11-29: `3.14159.round(2)` が master と同じ（c10）。108bbb1（core-23）。`floor(n)` は未済。
- [x] （fa-1 の残り の一部）Optcarrot は ARGV を読んだうえで、次は `FloatNode` で止まる 確認 2026-11-29: Optcarrot が素のまま `-f 20` で checksum 38895（master と同じ）で走る（33 行目の項の確認と同じ）。26be0d1。
- [x] 2026-11-27 11:16 JST（core-5 のマージ後の関門）: `make test` の通常の実行が、集計の前に rubyharness の `run_specs.rb:78` の `Errno::ENOENT` で落ちた。読もうとした `t/hand/toplevel_def_object_1103_w.tmp.rb` は corpus の外から現れた一時ファイルで、別の実行（同じ `t/` を共有する他の session か agent）が作って消したものとみられる（未確認）。いまも 1 つ残っているが、lead が作ったものではないので消していない。rubyharness の側で、一時ファイルを corpus の外に置くか、glob から外す必要がある（上流の harness の話なので user に報告） 要確認（stale?）: 同じ根の `run_specs.rb` の修正は rubyharness f5d95a2（done.md、上の済みの項） 確認 2026-11-29: rubyharness の `tools/run_specs.rb:56` が `files.reject! { |f| f.match?(/(\.tmp|_tmp_\d+)\.rb\z/) }` で一時ファイルを除いている（`~/ruby/rubyharness` の commit f5d95a2 が存在: 「run_specs: skip *.tmp.rb ...」）。`t/hand/` に `syntax_check_warnings_tmp_*.rb` は 9 本残っているがこの regexp で除かれる。
- [x] （「テスト中の異常な待ち」の残り の一部）ハングする既知のテストを `SKIP_LIST` に入れるか STRESS の timeout を縮める。 確認 2026-11-29: Makefile:12 `SKIP_LIST ?= $(if $(STRESS),tools/known-hangs-stress.list,tools/known-hangs.list)`、`tools/known-hangs.list` が存在。
- [x] **user 依頼（2026-11-28）** `[P1][M]`: 「nil_p 命令っているの？　nil ならジャンプ、みたいな命令のほうがよくない？」— lead の調べ: `nil_p` を出すのは `a&.b`（compile.rs `safe_navigation`）と pattern の `deconstruct` の cache の 2 か所だけで、どちらも直後が `branch`。線形コードでは `NilP` は `slow_op` にあり、`a&.b` 1 回で `slow_op` を 1 回通る。YARV は `branchnil`。lead は「A: SSA は `nil_p` + `branch` のまま、線形コードで `branch_nil` にまとめる（JISSAN を Ruby から離しておくため）/ B: bassan の terminator に `branch_nil` を足して `nil_p` を消す」を出し、user「ん－、Ruby 特化でいいや。別言語作る余裕無さそうだから。」→ **B**（JISSAN は Ruby 特化でよい、design.md 2）。コンパイラと `run` に触るので core-10 の後。`branch_nil` は `run` に置く単純な命令、命令数を測る、bassan.html と `tools/check_bassan_doc.rb` を通す。**済み**（nil-1、merge fa937dd）: bassan の `Term::BranchNil`、`nil_p` は消した。agent の報告: nil の `a&.b` 1 回で −81 命令、fib / tak −0.15 %。lead の m22（rubyharness da30995）: PASS 5134 / STRESS 5128 / no-opt 5134、WCRASH 1・STRESS の timeout 1（`fiber_pool_reuse`）はもとから。（2026-11-29 lead が確認して移した: merge fa937dd がある、crates に `NilP` が 0 件。`[x]` を付け忘れていた）
- [x] **user 依頼（2026-11-28）** `[P1][S]`: 「BASSAN 命令リファレンスは最新？　命令の順番がバラバラなので、カテゴリごとにまとめてほしい。」— lead の確認: 最新でない。`enum Insn` のうち 17 命令（`new_array` / `splat_array` / `concat_array` / `new_hash` / `new_range` / `new_env` / `outer_env` / `block_proc` / `new_lambda` / `new_string` / `concat_strings` / `to_s` / `get_instance_variable` / `set_instance_variable` / `singleton_class` / `get_constant_from` / `set_constant_in`）に表の行が無い。**済み**（doc-1、merge 2d3f149）: 60 命令すべてに行、8 つの種類ごとの表、古い記述（`get_local` の書式、5b 章の環境、8・9 章）を直した。マージのたびに `ruby tools/check_bassan_doc.rb` で抜けを見る。（2026-11-29 lead が確認して移した: merge 2d3f149 がある、`check_bassan_doc.rb` は 59 / 59、artifact は version 16。`[x]` を付け忘れていた）
- [x] **user 依頼（2026-11-28）** `[P1][M]`: 「CRuby (yjit, zjit) との比較を入れておいてね。」「ベンチマークは sp4 でやってね（sp3 でもいいけど）」— fib / tak / loop / gcd と Optcarrot を garuby・CRuby master（インタプリタ・YJIT・ZJIT）で sp4 で、ベンチごとに。**済み**（bench-1、`~/ruby/src/trials/2026-11-28-garuby-vs-cruby-jit/`、artifact https://claude.ai/artifact/3ge35JXhQykJ9sMQfNiuy2）。Optcarrot `-f 180` の fps 中央値: garuby 14.2、CRuby 59.5、YJIT 305、ZJIT 322（n = 5）。（2026-11-29 lead が確認して移した: trials の README がある。残りは todo.md の「bench-1 の残り」。`[x]` を付け忘れていた）

- [x] core-23（sonnet、merge 108bbb1）: `Array#shift(n)` / `pop(n)`、`String#to_i(base)`、`Float#round(digits)`（`half:` は無い）、`Numeric`（Integer と Float の superclass、`BUILTIN_CLASSES` の末尾 47 番に足した）。agent の報告: 最後まで走るファイル 427 → 429、CAT の PASS は array 187 → 216・float 29 → 46・numeric 8 → 15、新しい CRASH / TIMEOUT 無し、起動 +16K。lead: `cargo test --workspace` 通る
- [x] core-22（sonnet、merge 1551446）: core-21 の退行を直した。`min` / `max` / `min_by` / `max_by(n)` は全部を sort せず n 個を保つ（Rust の `Array#__nbest`、候補は root した Array）、`Range#min` / `max` を CRuby どおり（終わりの無い・始まりの無い Range の RangeError）、`Range#first(n)` / `last(n)` は Range を全部作らない、`Array.new` / `range_to_vec` は 2^32 要素を超えると ArgumentError（CRuby は NoMemoryError、garuby に無い）。`range_nmin_stream_1125` は WCRASH → 最後まで（同点の順だけ違う）、`range_min_super_bt_label_1019` は TIMEOUT → `Module#set_temporary_name` で止まる。`CAT=range` PASS 51 → 96。prelude 版は起動 +2.1M だったので lead が Rust に移させた（最終 +23K）。lead: `cargo test --workspace` 通る。`timeslice_busy_main_1123t` は Thread が無いため（`Thread.new` のブロックが走らない）と分かったので known-hangs に入れた（084456a）
- [x] （もとの項目、core-22 で調べた）`[P2][S]` m25 で新しい TIMEOUT: `timeslice_busy_main_1123t`（3 つの形とも。どの merge からかは未確認、core-17 の `Thread` 定義か core-21 で先に進んだか）、`range_min_super_bt_label_1019`（core-21）、STRESS だけ `fiber_suspended_weak_1120`（もとからの `fiber_pool_reuse_1122` と同じく、終わっていない Fiber を回収しないためと推定）。known-hangs には足していない
- [x] 全体の関門 m25（lead、master f9d2c81 = core-15〜21、rubyharness b87c3ff）: PASS 10580 / STRESS 10559 / no-opt 10580（m24 は 5212、rubyharness の版も変わった）。WCRASH 2（もとからの `range_huge_fixnum_walk_1125` と core-21 の `range_nmin_stream_1125`）
- [x] core-21（sonnet、merge f9d2c81）: `tools/why.rb` の上位から、`dup` / `clone`（Plain・String・Range、`initialize_copy`）、`String#+@` / `-@`、`String#[]` / `slice` の (start, len)・Range・部分文字列、Enumerable の `min` / `max` / `min_by` / `max_by(n)`・`find` / `detect(ifnone)`・`tally(h)`（prelude）、`GC.start`（次の割り当てで collect）/ `GC.count`。agent の報告: 最後まで走るファイル 364 → 421、CAT の PASS は hash 229 → 1807 など。lead: `cargo test --workspace` 通る
- [x] （もとの項目）`[P2][S]` fileutils の次: `Array#compact!`（17 本）、その先は未確認。`String#sub` / `gsub` / `encode`、Rational と XString のリテラル。`&` / `|` は `uniq` と同じ O(n·m) の `eql` の走査（大きい Array で遅い）。`Method#parameters` が入ったので、core-15 の `Warning.__cat_warn`（いまは Rust の `warning_cat_warn`）の「ArgumentError の文面で見分ける」やり方を `parameters` で置き換えられる
- [x] core-20（sonnet、merge 3a74cd3）: `Array#compact!`、`String#intern`、`warning_cat_warn` は再定義された `Warning.warn` の arity が 1 でないときだけ `category:` を渡す（CRuby の error.c と同じ。エラーの文面で見分けるのをやめた）。`require "fileutils"` の 15 本のうち 14 本は `fileutils.rb:2666` の String の `module_eval`（`eval` が要る）で止まる。1 本は `String#encode`。lead: `cargo test --workspace` 通る
- [x] core-19（sonnet、merge c59d8cb）: `Array#&` / `#|`、`Method#parameters` / `UnboundMethod#parameters`（コンパイラが持つ引数の文字列から）、`Array#map!` / `collect!`。fileutils を使う 29 本のうち 17 本が `fileutils.rb:2591` の `Array#compact!` で止まるところまで進んだ（PASS はまだ増えない）。lead: `cargo test --workspace` 通る
- [x] core-18（sonnet、merge 929f4aa）: `Kernel#methods` / `public_methods` / `private_methods` / `protected_methods`、`Integer` / `Float` の `positive?` / `negative?`、`set_backtrace` に Location の Array（`backtrace_locations` はそれを返す）。agent の報告: CAT の PASS が exception 66 → 74、kernel 47 → 54、method 121 → 129、object 28 → 35（落ちた PASS 無し）。fileutils を使う 31 本のうち 18 本が `methods` で止まっていて、いまは `fileutils.rb:2590` の `Array#&` で止まる（「85 本」は core-10 の agent の数え方）。lead: `cargo test --workspace` 通る
- [x] core-17（sonnet、merge 7c0d870）: `Exception#backtrace_locations`（結果の Array は exception に保存して毎回同じものを返す）、`Kernel#caller` / `caller_locations`、`Thread::Backtrace::Location`（`path` / `lineno` / `label` / `base_label` / `absolute_path` / `to_s` / `inspect`）。`Thread` は中身の無いクラスとして定義した（`defined?(Thread)` が真になる。rubyharness で見るのは 1 ファイル）。`backtrace_locations` で止まっていた hand の 9 本のうち 3 本が照合先と同じに。`CAT=exception` PASS 66 → 70（agent）。lead: `cargo test --workspace` 通る。起動 +30K 命令
- [x] core-16（sonnet、merge d5c6bfe）: `Warning` と `Kernel#warn` を prelude から Rust の builtin に移した（ふるまいは同じ。違い: 再帰した Array を `warn` に渡すと `[...]`、`Warning.[]` を再定義しても `warn` は見ない、エラーの backtrace に prelude の行が無い）。lead が測った空のスクリプト: 19.6M → 17.30M 命令（core-14 の前の 17.3M に戻った）。`cargo test --workspace` 通る、build の警告 0
- [x] core-15（sonnet、merge 24d4385）: `Kernel#warn`（`uplevel:`・`category:`、`Warning.warn` を通る。それまで garuby に無かった。rubyharness で `warn` を使うファイルは 64）、`$/`・`$,`・`$;`・`$\` に nil 以外を入れたときの非推奨の警告（`Warning[:deprecated]` のときだけ）、`Warning.warn` の arity -1。lead: `cargo test --workspace` 通る。`CAT=warning` / `gvar` の PASS は変わらず（`warning_stderr_1122` は `stringio` が要る）
- [x] 全体の関門 m24（lead、master 1948b2e = perf-2〜core-14、rubyharness b906a5a）: PASS 5212 / STRESS 5206 / no-opt 5212、WCRASH 1（`range_huge_fixnum_walk_1125`）・STRESS の timeout 1（`fiber_pool_reuse_1122`）・REF_TIMEOUT 1（`uniprop_forms_1125p2`）はもとから。新しい落ち・timeout は無し
- [x] （もとの項目）core-14 の残り: `$/`・`$,`・`$=` の非推奨の警告、`Warning.warn` の arity が CRuby と違う（-2 と -1）、`Array#frozen?` が無い、`Kernel#warn` の `category:`。**起動の費用が増えた**: prelude の `Warning` で空のスクリプト 17.3M → 18.2M 命令（+5 %、全ベンチ +0.87M）。起動の費用の項目（prelude を毎回 parse・compile）と合わせて見る
- [x] core-14（sonnet、merge 8bd6e7c）: core-13 の残りのうち、定数の再代入の警告を `Warning.warn` に、`Warning[]` / `[]=` / `categories`、`$-W`、`$0 = obj` の `to_str`、`$PROGRAM_NAME` を `$0` の別名に。ついでに `can_raise` から `SetConstant` / `GetGlobal` を外した（警告が例外を出しうる）。lead: `cargo test --workspace` 通る
- [x] （もとの項目、core-13 で調べた）rubyharness の `CAT=gvar` / `special_gvar` の hand のテスト 7 本（`gvar_alias_runtime_1127`、`gvar_alias_type_error_1021`、`gvar_or_assign_no_warning`、`gvar_reassign_fast`、`gvar_special_1122b`、`gvar_uninitialized_warning`、`special_gvar_scope_1123c`）が master でも落ちる（core-12 の agent が見つけた、理由は未調査）。`$g = i` の 1 回 636 命令の残りの内訳も未
- [x] core-13（sonnet、merge ddcc313）: 下の 7 本の最初の差を直した。TypeError の文面に書いた名前（別名）、`$-0` / `$-F` / `$-d` / `$-v` / `$-w` を別名に、`Module#const_source_location`、`$VERBOSE = true` で未定義のグローバルを読むと `Warning.warn`（prelude に `Warning` モジュール、`warn` だけ）、`$x ||= v` は読まない、`$.` を Integer に・`$VERBOSE` を true / false / nil に、`$*` などを読み取り専用に。`CAT=gvar` の PASS 行 48 → 65（agent）。lead: `cargo test --workspace` 通る（agent は一度 3 つ落ちたのを見て再現しなかった）。7 本とも最後までは通らない: IO オブジェクト（`$stdout` が nil）、`eval`、Regexp の stub の外、`String#encode`、バッククォート（XStringNode）と Thread が要る
- [x] core-12（sonnet、merge d93f28e）: core-10 の残りのうち lead が気づいた 2 つ。`SUPER_SKIP_SHIFT` とフレームの flags の重なりを compile 時に検査（flags の一覧は手書きなので、flag を足したら assert にも足す）、ふつうの `$x = v` は名前の String を作らない（`$g = i` を 1,000 万回で −3.6 % 命令、まだ 1 回 636 命令）。fib / tak / gcd / loop ±0.0003 %（agent）。lead: build の警告 0
- [x] core-11（sonnet、merge 66b1574）: `$@`（`$!.backtrace`、代入は `set_backtrace`、`$!` が無ければ ArgumentError）、`Exception#cause` と `raise` の `cause:`、`defined?($1)` / `$&` / `$~` など（一致があるときだけ）。builtin を足した: `Exception#cause`、`Exception#set_backtrace`。agent の報告: `make test CAT=exception` PASS 51 → 66、命令数 ±0.001 %。lead: build の警告 0、`cargo test --workspace` 通る。全体の `make test` は回していない（メモリ）
- [x] （もとの項目）`[P2][S]` 未計測の関門: perf-2 のマージ（fa9d9d7）の lead の m23 は素の `make test`（PASS 5134）の後、`STRESS=1` と `--no-opt` の途中でメモリ不足で止められた（agent は 3 つとも PASS が変わらないのを見ている）。core-11 も全体は未。メモリに余裕があるときに全体を 1 回
- [x] perf-2（merge fa9d9d7、`~/ruby/src/trials/2026-11-28-garuby-slow-op-copy/`）: `slow_op` が op を読み直す、inline cache を参照で読む、`leave` がフレームを copy しない。sp4 の時間（n = 10、中央値）: fib 1.228 → 0.948 s、tak 3.882 → 2.894 s、gcd 0.761 → 0.525 s、loop 0.777 → 0.563 s、Optcarrot `-f 180` 14.1 → 16.3 fps。11-26 の binary より fib 1.46 倍・tak 1.44 倍まだ遅い（gcd・loop は速い）。PASS は 3 つの形とも変わらず（agent）。残り: nil で埋める（51 / 呼び出し）、`reload!`（46）、`reg!` の長さの検査（約 40）、dispatch の既定の腕、`class_of` の関数呼び出し、`opt_send(op: Op)` の値渡し、`unwind` のフレームの copy。どれも opus の作業（token の決まりの間は止める）。rubyharness の FAIL 行の合計は同じ binary でも揺れる、`regexp_deep_match_fiber_1115` は照合先の側で揺れる
- [x] （もとの項目）**perf-2: `slow_op` が `code.ops[pc - 1]` を読み直す**（patch は trials の `patches/slow-op-reads-op.patch`、2 行）。開発機の cycles の中央値: fib −13 %・tak −17 %・gcd −34 %・loop −38 %（命令数は −0.7〜3.5 %）。`make test` / STRESS は未。sp4 で測り直す。nil-1（`run` に触る）の後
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
- [x] （bignum-1 2026-12-16）Bignum（ヒープオブジェクトと GC の項の Bignum）: Fixnum を超える Integer をクラス Integer の凍ったヒープオブジェクト（`Body::Bignum`）にした。設計と別案・残りは docs/bignum.md。`tools/why.rb` の Bignum の止まり（`Integer#**` 約 117・整数リテラル 26 ほか）は 0 本。
- [x] `[P3][S]` 要旨: `Range#sum` のブロック付きで端が Bignum（2**62 以上）の範囲（enum-1 2026-12-16、`range_sum_block_huge_1125.rb` の残り 6 行）: `(1..2**64).sum { |x| break x if x > 3; x }` は CRuby が 4、garuby は NotImplementedError "the result is not a Fixnum (Bignum is not implemented)"（`Range#each` が Bignum の端を回せない。Bignum の項）。`cov_branch38_1128.rb` は 350 行目 `Integer#**` の Bignum で止まる（Bignum の項）。`string_scanner.rb` の STRESS timeout は負荷と判断されていた（stress-2 で単独計測、done.md の fix-41 の後の項）
  - bignum-1（2026-12-16）: `range_sum_block_huge_1125.rb` は CRuby master と一致（Range#each が Bignum の端を回す）。`cov_branch38_1128.rb` の 350 行目は通り、次の止まりは Bignum の外（`hq3` 以降の Hash の引数）。
- [x] （enum-1 2026-12-16、stress-3 の `cov_enum114_1130.rb` の差）`Enumerator#feed`（値は `yield` の戻り、2 回目は TypeError "feed value already set"、`rewind` で消える。Chain / Product は undef）、`StopIteration#result`（each の戻り値。`loop` も返す）、next 済みの Enumerator の `dup` / `clone`・Lazy の段の追加は TypeError "can't copy execution context"（終わった / 未開始は可）、frozen の `next` / `peek` / `rewind` / `feed` は FrozenError（クラス名付き）、each の中の例外の後は最初からやり直す、`loop` の block 無しは Enumerator（size Infinity）、`Enumerable#slice_before` / `slice_after`（無かった）、ArithmeticSequence の `dup` / `clone` は TypeError "allocator undefined"、Yielder の inspect、匿名 class の instance の inspect `#<#<Class:0x…>:0x…>`、`each_slice(2).size`（size が nil のとき nil）、Lazy#first は dup を通さない。`cov_enum114_1130.rb` のは actual: 4599 行で `loop` の NotImplementedError により途中停止・CRuby の出力と違う行が 455、expected: 4630 行（CRuby）。直した後は 4630 行で CRuby と違う行 39。prelude.rb の `Enumerator#next` / `peek` / `rewind` を enumx.rb へ移した（起動 18.11M → 17.59M 命令）。テスト `enum_feed_result.rb` `enum_dup_frozen_loop_range_sum.rb` `enum_slice_before_after.rb`。残りは todo
- [x] （enum-1 2026-12-16）`Range#sum` のブロック付きが範囲を Array にしていた件: ブロック付き・Fixnum の端でない場合は Enumerable#sum（late.rb、`__enum_sum`）の `each` で足す（`(1..2**40).sum { |x| break x if x > 3; x }` は actual: ArgumentError "array size too big"、expected: 4）。`range_sum_block_huge_1125.rb` の Bignum の端を使わない行は CRuby と一致。残り（Bignum の端）は todo

- [x] **fix-43 の残りのうち `Array#flatten` / `flat_map` の to_ary と `nomethod_recv_name_gc`（fix-44、2026-12-16）** `[P3][S]`: `Array#flatten` / `flatten!` / `Enumerable#flat_map` / `Lazy#flat_map` が `to_ary` を呼ぶ（CRuby の rb_check_array_type。`[1, A.new].flatten` で `A#to_ary` が `[2]` のとき actual `[1, #<A>]` / expected `[1, 2]`）。flatten は、どの要素も to_ary を持たない間は前と同じ呼び出しも割り当ても無い走査（`to_ary` がどこかで定義されたかの flag、その後はクラスごとの lookup）、持つ要素に会ったら CRuby の flatten と同じ反復（結果と走査中の Array を VM の roots に置く）。`flatten!` は ext.rb から Rust へ（`[[1], 2].flatten!(0)` actual `[[1], 2]` / expected nil）。`Hash#flatten` を足した（ext.rb、`hash_flatten_to_int`）。NoMethodError の受け手の名前: クラスの `name`、nil か例外なら `inspect` を Ruby で呼ぶ（CRuby の name_err_mesg_to_str。どちらかが builtin でないときだけ、`method_missing` の経路だけ。String でなければ `#<Class:0x...>`）。テスト: `tests/rb/array_flatten_to_ary.rb`（to_ary が割り当てる、STRESS で GC 12,281 回）、`tests/rb/nomethod_recv_name_ruby.rb`。命令数（instructions:u、3 回）: `p 0` 起動 25.804M → 25.852M、fib +72K・tak +38K・gcd +37K・loop −5K（いずれも起動ぶんの定数）、Optcarrot 47,875.65M / 47,875.73M → 47,875.84M / 47,875.85M（checksum 59662）、flatten の micro（入れ子 Array、40 万回）1,350.98M → 1,347.24M（systemd-run の scope の中。scope の外では 1,334.0M → 1,379.6M で、malloc の振る舞いが環境で変わる）、flat_map の micro 1,855.80M → 1,907.77M（+2.8 %、`is_a?(Array)` → `__conv(r, 5)`）。make test（base 69ea2d3 → 最終）: hand PASS 260,128 → 260,530、cov・syntax 同じ、TIMEOUT 0。STRESS=1（最終）: TOTAL PASS 257,123 / FAIL 624,899、CRASH・WCRASH・TIMEOUT 0。
- [x] **fix-42（2026-12-11）の残りのうち局所の原因（fix-43、2026-12-16）** `[P3][S]`: `Range#hash` / `Hash` のキー（内容で hash・`eql?`。`{(1..3) => :a}[(1..3)]` actual nil / expected :a）、Hash の iteration 中の変更は既にあった（`replace` だけ足した）、frozen は freeze-1 / 2 で済んでいた（一覧から消えた）、`class C < nil` の TypeError は fix-36 で済み。直したもの（CRuby master と比べた actual / expected はコミットメッセージと `crates/garuby/tests/rb/{range_hash,string_to_str_args,core_small_fixes_43,builtin_subclass_dup}.rb`）: String の引数の `to_str` / `to_int`（`+` / `<<` / `include?` / `start_with?` / `end_with?` / `tr` / `delete` / `rjust` / `split` は Rust の `str_at`、`delete_prefix` / `delete_suffix` / `index` / `rindex` / `[]=` / `insert` / `prepend` / `slice!` は ext.rb の `__sconv` / `__iconv`。BasicObject の引数でも NoMethodError にならない）、`String#upto`（ext.rb、CRuby の rb_str_upto_each）、`Array#fetch_values`、`Array#fill` のブロック形（3 引数のブロック形の ArgumentError）、`Numeric#abs` / `magnitude`（Numeric の子クラス）、`Hash#compact` は default と default_proc を残す、`Hash#find` は `[k, v]` の 1 引数を yield、`Hash#replace` の iteration 中の RuntimeError、`Range.new` の bad value（`<=>` が nil）とリテラルの `("a"..5)`、Method / UnboundMethod の `==` が alias を同じとする（`Float#modulo` と `%`）、`Integer#==` / `Float#==` は非数値の相手に `other == self` を送る（CRuby の num_equal）、Array / Hash の `dup` が subclass と ivar を残して `initialize_dup` を呼ぶ、Range の subclass の `new`、String subclass の Hash キーは subclass のまま（凍結しない）。ext.rb の `alias` 行も名前の走査（`ext_defines`）に入れた。**見つけて直した別の不具合**: `ary_cmp`（`sort` / `max` の `<=>` が nil のときの message）が `<=>`（Ruby）の呼び出しをまたいで古い Value を読んで panic（cov_cmpret238_1130、Integer#== の変更で GC の時機が変わって出た）。測り方: t/hand 3031 本の stdout の行集合の差。同じ 766 → 799、差 1〜5 行 451 → 429、同じだったのが違うようになった本は 0、新たに通った 33 本。`make test`（INTERP を base と最終）: PASS 259220 → 261346（cov 1174 → 1177、hand 258001 → 260124）、TIMEOUT 0 のまま。`make test STRESS=1` は最終で PASS 256727、TIMEOUT 0、WCRASH 0。Optcarrot の checksum 59662、命令数 47,877,062,774 → 47,875,703,687、`p 1` 25,803,425 → 25,797,810。残りは todo の fix-43 の項。
- [x] **fix-41 の後 STRESS で新しく timeout する 2 本** `[P2][S]`（stress-2、2026-12-15、master a3356d7 の上）: (1) `range_sum_block_huge_1125.rb`: 原因は fix-40 の `sum`（late.rb の Kahan-Babuska）で確定。`(1..2000000).sum { |x| x % 3 }` が fix-40 の前（d364fc9）1.54G 命令・今の master 8.15G、`sum(0.5) { 1 }` は 2.28G と 19.06G（instructions:u）。1 要素ごとの Ruby の型検査（builtin の send は 1 回約 500 命令。`Integer === e` 1 つで 2M 要素に約 1.2G）と `|*e|` の splat（約 1,100 命令）。直し: Array 向けの native な `Array#__sum_head`（array.rs。init が fixnum / Float、値が fixnum / Float の間は Rust で足し、Float が出たら Kahan-Babuska、それ以外が出た所で `[状態, 消費数, その値, c, float か]` を返して late.rb の `__sum_step` が続ける）と、Range / Array の ループでは splat なし・Integer + Integer を ループ内に残した。同じ 2 行が 0.76G と 0.75G、テスト全体は 1.93 s → 0.11 s（STRESS 0.22 s）。出力は CRuby master と同じ（`crates/garuby/tests/rb/enum_sum_native_head.rb`、Kahan・NaN・Infinity・Rational・Complex・break・例外・空配列の `-0.0`・kept block が nil を返す）。(2) `cov_branch38_1128.rb`: 二分で 54 行目 `t("j6") { [JSelf.new].join(",") }`（`to_ary` が `[self]` を返す）が原因。garuby は SystemStackError まで再帰（plain 0.50 s、STRESS は GC のたびに深いスタックをたどって 150 s でも終わらない）、CRuby は `ArgumentError: recursive array join`（`to_ary` の返す Array でなく object を guard する）。直し: array.rs `join_into` の to_ary の枝にも `rec_enter(Rec::Join, x)`。plain 0.50 → 0.07 s、STRESS 150 s 以上 → 4.8 s（テストは 350 行目の `Integer#**` の Bignum で止まる）。test: `array_join_to_ary_self.rb`。`make test`（INTERP を base の binary と最終で）は PASS 257772 / FAIL 627873 / WCRASH 1 / TIMEOUT 0 で同じ（途中で `[].sum(-0.0)` が 0.0 になる退行と、kept block が nil でなく値を返す退行を cov_fspec309_1201・freeze_enum_glob_struct_1020 で見つけて直した）。`make test STRESS=1` の最終: PASS 250362、WCRASH 1（fiber_deep_nest_1206）、TIMEOUT 2: `string_scanner.rb`（単独の STRESS で 116 s、上限 120 s。base の binary でも timeout の既知）と `cov_enum114_1130.rb`（単独の STRESS で 57 s、base の binary でも 58 s で変わらず。harness の並列・他 session の負荷で 120 s を超えた）。この 2 本は上限すれすれで、負荷で timeout になる。Optcarrot の checksum 59662、命令数 47,892,727,876 → 47,892,592,262、`p 1` 25,754,422 → 25,758,230。

  - [x] `[P2][S]` 要旨: fix-37（2026-12-11、63d7d4c から）`Object#freeze` の調査（実装はしていない）と、局所で直せた分。**今**: `Kernel#freeze` は何もせず、`frozen?` は即値・Float・Range だけ true（`builtins.rs`）。FrozenError が出るのは Class の ivar set の `_ =>` 腕（`vm.rs` 2248）と `ext.rb` の String の 1 メソッド・`Set` / `Data` / `Complex` / `Rational` の自前の `frozen?` だけ。**ヒープの種類**（`heap.rs` `Body`）: Plain・String・Float・Array・Range・Hash・Env・Proc・Exception・Fiber・Method・Binding・Regexp・MatchData（Moved は GC 中のみ）。`Object { class: u32, shape: u32, id: u64, ivars: Vec, body }`、header は 8+8+24+body で空きの padding は無い。**id は割り当て時に決まり、再利用せず、移動しても変わらない**（`object_id` は `8 * id`、`WeakMap` / identity hash も id）ので、id をキーにした外付けの set は GC で動いても有効だが、死んだ id の掃除（WeakMap と同じ仕掛け）が要る。**フラグの置き場の案**: (a) `id` の最上位 bit を FROZEN にする（レイアウト不変、GC は Object ごと写すのでそのまま動く、`id` の読み手は `object_id` と identity hash の少数で、そこを mask する）。(b) shape の「凍結した双子」: freeze で shape を凍結版に付け替える。ivar set は shape をキーにした inline cache なので、凍結版は cache に当たらず slow path で FrozenError にでき、**ivar 書き込みの hot path は命令数が増えない**（shape を持たない Array / Hash / String の本体は別に要る）。(c) 外付けの `HashSet<u64>`: 書き込みごとに hash 引きで Array#[]= に重い、却下。**書き込み側で検査が要る所**: ivar set（`set_ivar` と attr_writer・ivar set 命令、(b) なら cache の外）、Array（`array.rs`、`[]=` `<<` `push` `pop` `shift` `concat` `clear` など変更系 数十）、Hash（`hash.rs`、`[]=` `delete` `store` `clear` `merge!` など）、String（`strings.rs`・`ext.rb`、`<<` `replace` `sub!` `gsub!` `upcase!` など `!` 系と `setbyte` `insert`）、`define_method` / `instance_variable_set` / `remove_instance_variable`、Struct の setter。**費用**: 起動は freeze を使う Ruby 側の `.freeze` 呼び出し（prelude の定数など）が実際に凍結するようになるだけで、検査は load + test 1 回（id の bit か shape）。Optcarrot は Array#[]= と ivar set が熱いので、(a) は Array#[]= に 1 load+test（同じ cache line の `Object` header 上）が増える見込みで、命令数は +0.1〜0.3 % の範囲と見積もる（測っていない、実装時に sp4 で）。**rubyharness への依存**（`t/{cov,cruby_cov,hand,syntax}` 920 本のうち）: `FrozenError` を含む 172 本、`frozen?` を含む 553 本、`.freeze` を含む 683 本。ただし CRuby と出力が違うファイルはほぼ全部（zlib などの別の理由）なので、「frozen のせいで落ちている本数」はこの grep では出せない（`tools/why.rb` の上位に frozen の項は無い）。`tools/why.rb` の止まりでは出ず、出力の差として現れる種類の不具合。**おすすめ**: (a) の bit を `id` の最上位に取り、ivar set は (b) の凍結 shape（hot path 無変更）にせず最初は (a) の 1 test で足す、Array / Hash / String の変更系に `check_frozen` を 1 関数にまとめて入れる。freeze 後の `dup`（凍結しない）・`clone`（凍結を引き継ぐ、`clone(freeze:)`・singleton）・`String` リテラルの `# frozen_string_literal: true`（`ParseOpts.frozen_string_literal` は今 0 固定）・定数の `.freeze` の順に広げる。呼び出しの経路には触れない。1 回で入れる大きさではなく、(1) bit と `freeze` / `frozen?` / FrozenError の文面、(2) Array、(3) Hash、(4) String、(5) ivar、の順に 1 つずつ Optcarrot の命令数を測りながら。**直した**（局所）: `dup` が `initialize_dup(orig)` を呼ぶ（既定は `initialize_copy`）、`clone` が `initialize_clone(orig)` / `initialize_clone(orig, freeze: x)` を呼ぶ（`Kernel#__copy0` + `late.rb`。Array・Hash・Module など dup が Kernel のものでないクラスの clone は hook を呼ばない）、`Object#to_s` / `inspect` が `#<Foo:0x0000000000000008>`（id から作った 16 桁、ivar 付きは `#<Foo:0x... @a=1>`）（`tests/rb/dup_clone_hooks.rb`）。**直さなかった**: `inspect` の `"\0"` を `"\u0000"` にする: やってみたが、String に encoding が無いので `0.chr`（CRuby では `"\x00"`）が `"\u0000"` になり `enum_implicit_conv` が落ちたので戻した（per-String encoding の項に載せる）。即値・Float・Range の `frozen?` は既に true。 **済み**（freeze-1、2026-12-16、6dd67c7・0608e49・a9b9653・d6f93c5、docs/frozen.md）: 凍結の bit は `Object::shape` の最上位（fix-37 の案 (a) の `id` ではない。ivar の cache の道に検査が要らないため）。残りは todo「freeze-1 の残り」。
- [x] （fix-28 2026-12-11）遅く読む `<internal:...>` の source（ext.rb・late.rb・math.rb・complex.rb・encoding.rb など）が、利用者が先に定義したメソッドを上書きしていた（actual: `class Array; def union(*) = :mine; end; p [1].union([2]); p "a".ord; p [1].union([2])` が `:mine` / `97` / `[1, 2]`、expected: `:mine` / `97` / `:mine`）。`Vm::set_method` が利用者の定義（prelude の後）を記録し、`load_source` が `<internal:` の間 `internal_load` を数え、その間の同じ (class, name) の定義を飛ばす（`require` される strscan 等は対象外）。`module Math` / `class Mutex` は先に math.rb / sync.rb を読む。`respond_to?` / `method_defined?` は ext.rb の名前なら ext.rb を読む。テスト `lazy_user_ext` / `lazy_user_math` / `lazy_respond_to`
- [x] （fix-15 2026-12-10）`Module#ruby2_keywords`（印を付けない no-op。delegate.rb が読めるようになり 12 本が先へ進む）、`Thread.current` / `Thread#[]` / `#[]=`（1 本のメイン thread の fiber ローカルの写し。pp.rb の `guard_inspect_key`）、`[*'a'..'c']`（String の Range の splat を `to_a` へ。`SplatArray` の Range の分岐に fixnum / nil の条件を足しただけ、vm.rs 1 行）、`Symbol#match` / `match?` / `=~`、`Regexp.escape` / `quote` の Symbol。why.rb の ok 1099 → 1115。起動 17,688K → 17,690K（+2.4K）。
- [x] （rat-1 2026-12-09）Rational: `crates/garuby/src/rational.rb` を最初の Rational で読む（stub は builtins.rs `rational_stubs`: `Kernel#Rational` / `#__rational` / `Integer#to_r` / `rationalize` / `quo` / `Float#to_r` / `rationalize` / `String#to_r`。`Rational` の定数は Time / Dir / Random と一緒に空で作る）。`3r` / `1.5r` は private の `Kernel#__rational(n, d)` の呼び出しにコンパイル（新しい命令なし、fib / tak / loop / gcd の `--dump-code` は不変）。四則・`**`・`<=>`・`==`・`coerce`・`round` / `floor` / `ceil` / `truncate`（桁・`half:`）・`rationalize`・文字列の変換（CRuby の read_rat）。Integer / Float の演算・比較・`<=>`・`==`・`fdiv` は相手に `coerce` があれば呼ぶ（rb_num_coerce_bin / relop / cmp、Fixnum 同士の速い経路は不変）、`Integer#**` の負の指数は Rational、`Float#<=>` の無限大と `infinite?` を答える相手（flo_cmp）。tests `rational.rb`。why.rb の ok 969 → 1038、`make test CAT=rational` PASS 0 → 63（integer 17・float 125 は不変）。起動 +6.9K 命令（stub 8 つ）
- [x] （eval-6 2026-12-06、docs/eval.md の E5）eval のコードの cache（`Vm::eval_cache`。`100_000.times { eval("1") }` 68.09 s / 197.5 MB → 0.11 s / 14.9 MB、`Vm::scope_info` を二分探索に）、eval の中の引数なし `super`（`ScopeInfo::zsuper`）、E2 の残りの匿名の `*` / `**` / `&` / `...` の転送（`ScopeInfo` に `*` / `**` / `&`、prism の転送の印）、E4 の残りのレジスタの変数の Binding の文面。ついでに `Binding#eval` の既定のファイル名（eval を呼んだ場所）、引数なし `super` の `**rest` の順、メソッドの外の `super` の NoMethodError を CRuby に合わせた。tests `eval_cache.rb`・`eval_zsuper.rb`
- [x] （fx-1 2026-12-06、tmpdir.rb:30 の止まり）`File.expand_path`（`~` は HOME、`~user` は ArgumentError、相対は cwd か dir、`to_path`）・`File.absolute_path`・`File.stat` / `File::Stat` の基本・`File.directory?` / `file?` / `exist?` / `writable?`。`fileext.rb` を最初の呼び出しで読む（`File.method_missing` の stub）。tests `file_expand_path` / `file_stat`。rubyharness CAT=file PASS 1 → 15（dir / io は同じ）。`Dir.tmpdir` は通り、次の止まりは todo「tmpdir を読むファイル」。起動の命令数: prelude に stub 1 行で +44K だったので、lead が stub を Rust（`builtins.rs` の `file_stub`、prelude の直後に定義）に移して 16,779,717 → 16,779,641（変わらず）
- [x] （lazy-1、merge 38f5b6a、2026-11-30）`Enumerator::Lazy`（lazy.rb、初めての `Enumerable#lazy` で読む。`map`・`select`・`reject`・`filter_map`・`flat_map`・`take_while`・`drop_while`・`take`・`drop`・`compact`・`uniq`・`grep`・`zip`・`with_index`・`eager`・`force`・`first`・`inspect` など）。止まっていた 23 本のうち 12 本が先へ進み 6 本が CRuby と一致。agent の報告: PASS 18916 → 20361、STRESS 18893 → 20338。lead: マージ後に、enum-1 の `yielder_stub` が受け手を読み込み（GC の起きうる所）の前に読んでいたのを直した（lazy-1 が自分の stub で見つけたのと同じ誤り）。Enumerator の subclass・無限の lazy の snippet を GC stress で CRuby と比べた。警告 0・`cargo test`・起動 18.13M・`unsafe` 29
- [x] （lead、2026-11-30）Symbol・NilClass・TrueClass・FalseClass が自分の `==` を持たず、Object に include したモジュールの `==` が `:a == :a` で呼ばれた（cmp-1 のマージの確認で見つけた、前から）。4 つに同一性の組み込みの `==` を足した（組み込みなので `opt_eq` の速い経路の前提は変わらない）。`tests/rb/own_eq.rb` を通常と `--no-opt` で CRuby と比べた
- [x] （cmp-1、merge 2026-11-30）core-23 の残りの「`Numeric` に `Comparable` を include していない（起動 +150K のため）」: +150K の原因は include のたびに `methods_changed(None)` が全演算子の再定義の印を数え直していたこと。include ではモジュールが定義する演算子だけを、そのモジュールを継ぐ演算子のクラスについてだけ数え直す（`update_redefined_for`、起動 −580K）。`Integer#between?` / `clamp`、`Integer.ancestors` に Comparable。比較の失敗の文面を CRuby の rb_cmperr に（`Enumerable#min` / `max` / `min_by` / `max_by` / `sort_by`、`Array#sort`、Integer / Float の比較）、`Module#<=>` / `<` / `<=` / `>` / `>=`。agent の報告: PASS 18562 → 18742、STRESS 18541 → 18721、PASS から落ちたファイル 0。lead: `vm.rs` の印の数え直しを読み（`NOT` の記号 ID が表の番号と一致すること、モジュールへの include が先へ伝わること）、include・prepend・`!`・`remove_method` で演算子を再定義する snippet をマージ前後の binary と CRuby で比べた。マージ後に警告 0・`cargo test`・起動 18.17M・`unsafe` 29
- [x] （enum-1、merge 2026-11-30）`Enumerator.new { |y| }` と `Enumerator::Yielder`（yielder.rb、初めて使うときに読む。起動は変わらず）。生成器は自分を受け手にした Enumerator で、`each`・Enumerable・`next` / `peek` / `rewind` はいまの Fiber の仕組みに乗る（Fiber と VM には触っていない）。止まっていた 14 本のうち 2 本が CRuby と一致、12 本は別の機能で止まる（todo）。lead: 差分を読み（Enumerator は prelude で作っていただけなので Rust で先に作っても開き直すだけ）、マージ後に警告 0・`cargo test`・無限の生成器の `take` を含む snippet を GC stress で CRuby と比べた
- [x] （lead、2026-11-30）small-4 の残りの `Object#<=>`（Kernel、`rb_obj_cmp`）。`<=>` を持たないクラスが Comparable を include すると `Comparable#==` と呼び合うので、同じ組でもう一度呼ばれたら nil（再帰の見張り `Rec::ObjCmp`、CRuby の Comparable#== の recursion guard と同じ答え）。次に止まっていた 5 本のうち `comparable_no_spaceship`・`object_spaceship`・`array_comparison_user` が CRuby と一致。`tests/rb/object_cmp.rb`（GC stress でも一致）
- [x] （small-4、merge 2ccce7b、2026-11-30）`Array#<=>`（`rb_ary_cmp`、再帰は長さで）、`Array.[]` / `Hash.[]`（受け手のクラスで、`initialize` を呼ばない）、`Class#allocate`（`class_new` と本体の選び方を共有、値のクラスは "allocator undefined"）、`NilClass#to_a`。`nil.to_f` は止まるファイル 0 本で見送り。agent の報告: PASS 18004 → 18421、STRESS 17983 → 18400、起動 +0.03 %。lead: `Hash.[]` のエラー文が `to_ary` の後に前の要素を使う所を直し、GC stress で CRuby と比べた。マージ後に警告 0・`cargo test`・起動 18.15M・`unsafe` 29
- [x] （small-3、merge 2026-11-30）`UnboundMethod#bind_call`（`bind` と検査を共有、`call_kw` で呼ぶ）。lead の brief にあった `grep` / `lines` / `scan` / `ord` は、いまの master で最初に止まるファイルが 0 本なので足していない（brief の本数は sub-1 より前の集計だった）。agent の報告: PASS 16987 → 17072、STRESS 16966 → 17051。lead: 差分を読み、マージ後に警告 0・`cargo test`
- [x] （lead、2026-11-30）why.rb の結果に残っていた Rust の panic 2 つ: `Array#*` に巨大な回数（`[0,0,0,0] * 2**61`、`array_bounds_1018.rb`）で `repeat` の容量があふれた → CRuby の ARY_MAX_SIZE の検査で "argument too big"、`String#*` も同じ形。非 UTF-8 の名前（`# encoding: euc-jp`、`symbol_source_encoding_1123e.rb`）でコンパイラの `name()` が `expect` で落ちた → コンパイルの入口で "not supported yet" にした（prelude では見ない）。`tests/rb/repeat_big.rb`
- [x] （lead、2026-11-30）`Float.new` / `Method.new` が Rust の panic（`float.rs:135` / `method.rs:168` の `unwrap`、中身の無い Float や Method を作っていた）。`class_new` の「new を持たないクラス」に Float・Method・UnboundMethod・MatchData を足した（`tests/rb/value_class_new.rb`）。set-1 が `cov_mixed11_1128.rb` で見つけた
- [x] （set-1、merge 2026-11-30）`Set`（Ruby の set.rb、初めての `Set.new` / `Set[]` / `to_set` で読む。起動 +0.025 %）。why.rb で Set で止まっていた 25 本のうち 12 本が最後まで走り、11 本が CRuby と一致。agent の報告: PASS 12807 → 13718、STRESS 12786 → 13697、PASS から落ちたファイル 0。lead: 差分の Rust 側を読み（Enumerable は builtin でないので Rust で先に作っても prelude が開き直すだけ）、Set と subclass の snippet を GC stress で CRuby と比べた
- [x] （sub-1、merge 2026-11-30）`String#sub` / `gsub` / `sub!` / `gsub!`（Rust。パターンは String と間に合わせの Regexp、置き換えは String の `\0 \& \1 \k<name>` など・Hash・ブロック、`$~` を設定）。why.rb で sub / gsub で止まっていた 73 本が 0 本に。agent の報告: PASS 12807 → 16982、STRESS 12786 → 16961、PASS から落ちたファイル 0、起動 +0.03 %。lead: 差分を読み、マージ後の `make test` が PASS 16981・CRASH 0・TIMEOUT 0（rubyharness 0e70fd7）、`cargo test`、`unsafe` 29
- [x] （small-2、merge 1202b50、2026-11-29）struct-1 の残りの `Hash#to_h` のブロック、`Array#dig` の TypeError、`Array#eql?` がユーザの `eql?` を呼ぶ、`Class#subclasses`、`Kernel#String`、`NilClass#to_i`。`Enumerable#to_h` も `to_ary` と CRuby の文面、`dig` は Rust に移した（起動 −1.1 %）。agent の報告: PASS 12538 → 12630、STRESS 12517 → 12609、PASS から落ちたファイル 0。lead: `Kernel#String` が `to_str` を呼んだ後に前の値を使う所を直し、GC stress で CRuby と比べた。起動 18.13M
- [x] （small-1、merge 2026-11-29）misc-1 の残りの `String#swapcase` と `downcase!` / `upcase!` / `capitalize!` / `swapcase!`、refl-1 の残りの `Symbol#name`・`Kernel#iterator?`・`Module#remove_const`、range-1 の残りの `minmax_by`。agent の報告: PASS 12301 → 12473、STRESS 12288 → 12460、PASS から落ちたのは `str_chilled_1124s.rb` 1 本で、前は早く止まって何も出さないので偶然一致していた。lead: マージ後に警告 0・`cargo test`・起動 18.35M（+0.93 %、prelude の `minmax_by`）
- [x] （struct-1、merge 2026-11-29）data-1 の残りにあった Struct の穴: ブロック付き `Struct.new`・`Struct.new("Name")`・`SS < Struct; SS.new(:x)`・`Struct[]`・`values_at`・`dig`・Hash のキーにしたときの `hash` / `eql?`・`deconstruct_keys`（`constant_pattern.rb`・`hash_pattern_deconstruct.rb`）・`to_h` のブロックの `to_ary`（Data も）・`inherited`。`Array#uniq` は hash / eql? で比べる。agent の報告: PASS 11960 → 12199、PASS から落ちたファイル 0、起動は変わらず。lead: range-1 と衝突した `Array#uniq` は struct-1 の Hash の形にし、受け手を毎回読み直す形に直した（ブロックが受け手を変えると CRuby と違った）。GC stress で CRuby と比べた
- [x] （refl-1、merge 71032d0、2026-11-29）`public_method_defined?` / `private_method_defined?` / `protected_method_defined?`（`inherit` 引数も）、`NameError#name` / `#receiver`、`Module#constants`（定義順）・`const_defined?`、`Proc#==` / `eql?` / `hash` / `dup` / `clone`。agent の報告: rubyharness の PASS 11836 → 12064、STRESS 11821 → 12043、起動 +0.1 %。lead: 差分を読み、マージ後に警告 0・`cargo test`・起動 18.18M を確かめた
- [x] （range-1、merge 1e0a811、2026-11-29）`range_minmax.rb`・`range_minmax_endless.rb` を known-hangs から外した、`(..5).max(2)` が `[5, 4]`、始まり・終わりの無い Integer の Range の `first` / `last` / `min` / `max` / `minmax` / `size` / `count` / `step` / `reverse_each` / `sum` / `to_a` を CRuby に合わせた、n-best（`min(n)` / `max_by(n)` など）の同点の順を enum.c の `nmin_filter` に合わせた（約 4,980 行の fuzz が CRuby と一致、agent の報告）、`uniq` のブロック、`Hash#min_by(n)` / `max_by(n)`。lead: マージ後に `Array#uniq` のブロック版の rooting を直し、配列を縮めるブロックを含む snippet を GC stress で CRuby と比べた
- [x] （misc-1、merge 6b82274、2026-11-29）core-23 の残りの「wrong number of arguments」のうち `Hash#default(key)`・`String#downcase(:ascii)`（`upcase` / `capitalize` の option も）・`Proc#call`（lambda の arity の文面は前から CRuby と同じだった）、core-15 の残りの「`print` が `$\` を見ない」（`$,`・引数なしで `$_` も）、fa-1 の残りの「ENOENT 以外の errno は `Errno::EACCES` などではなく `SystemCallError`」（`File.binread` の EPERM / EACCES / EEXIST / ENOTDIR / EISDIR / EINVAL / ENAMETOOLONG / ELOOP）。lead: 起動 +2.1 % だったので Errno のクラスを prelude から Rust に移した（59ceff7、18.22M → 17.95M、misc-1 の前は 17.83M）。関門は lead が debug の `cargo test`・新しいテスト 4 本を GC stress で確かめた。rubyharness の PASS は agent の報告（corpus が実行中に変わったので参考値）
- [x] `alias $a $b`（AliasGlobalVariableNode、2 ファイル。どちらも `$0`・`$;` の特殊なグローバルの別名で、ふつうのグローバルだけ入れても通るファイルが無い。新しい命令が要る） 要確認（stale?）: `alias $a $b` は core-8（b2e5526）で入った（done.md） 確認 2026-11-29: `alias $a $b` が master と同じ（`$a1 = 5; alias $b1 $a1; $b1`、`alias $semi $;` も、b1・c22）。b2e5526（core-8）。
- [x] `$@` の読み取り専用（`Exception#backtrace` が要る） 要確認（stale?）: `Exception#backtrace` は core-9（fe2846d）で入った。`$@` の読み取り専用は未確認 確認 2026-11-29: `begin; raise "q"; rescue; $@.class; end` と `$@ = ["x"]; $!.backtrace` が master と同じ（b2, b3）。
- [x] `tests/run.rs` は子プロセスを timeout なしで起動する。ハングすると `cargo test` が止まる（core-6 で 17 分止まった）。`timeout` で包むか `wait_timeout` を使う 要確認（stale?）: 子プロセスの 60 秒の timeout は fa-1（e3fcc7b）で入った（done.md）。ファイルは crates/garuby/tests/run.rs 確認 2026-11-29: crates/garuby/tests/run.rs:9 `const TIMEOUT: Duration = Duration::from_secs(60)`、11 行目に timeout 付きの子プロセスの起動（kill by PID）。e3fcc7b。
- [x] garuby に BasicObject のクラスが無いので、既定の `method_missing` は Kernel にある 要確認（stale?）: BasicObject は core-9（fe2846d）で入った（done.md） 確認 2026-11-29: `[Object.superclass, BasicObject.superclass]` が master と同じ（b12）、`BasicObject.private_instance_methods(false).include?(:method_missing)` と Kernel の方も master と同じ（d5）。fe2846d（core-9）。
- [x] `method_missing`: `def method_missing` を持つファイルが 61（grep）。core-N の残りに無かった大きな残り 要確認（stale?）: `method_missing` は core-7（752bb52）で済み（done.md） 確認 2026-11-29: `class MM1; def method_missing(n, *a); [n, a]; end; end; MM1.new.zork(1)` が master と同じ（b13）。752bb52（core-7）。
- [x] `$@`（`Exception#backtrace` が要る）、`raise` が `cause` を入れること 要確認（stale?）: `Exception#backtrace` は core-9 で入った。`$@` と `raise` の `cause` は未確認 確認 2026-11-29: `$@`（b2, b3）、`raise "b"` を rescue の中で（b4）と `cause:`（b5）の `e.cause.message` が master と同じ。fe2846d・66b1574（core-11）。
- [x] ブロック引数の自動展開（`|a, b|` に Array でない値 1 つ）で `to_ary` を呼ぶこと（yield のホットパスなので見送った） 要確認（stale?）: ブロック引数の `to_ary` は core-7（71c0662）で済み（done.md） 確認 2026-11-29: `o.to_ary` を持つ object 1 個を `[o].each { |a, b| }` に渡すと展開（b6）が master と同じ。71c0662（core-7）。
- [x] `alias $a $b`（`$;` `$/` `$~` などの特殊なグローバルの表が要る）、`defined?($1)` / `defined?($&)`（Regexp） 要確認（stale?）: `alias $a $b` は core-8（b2e5526）で済み。`defined?($1)` / `defined?($&)` は未確認 確認 2026-11-29: `alias $a $b`（b1）と `[defined?($1), defined?($&), defined?($~)]`（b15）が master と同じ。b2e5526・66b1574（core-11）。
- [x] `$!` はふつうのグローバル変数として持つので、`$! = x` が代入できてしまう（CRuby は読み取り専用）（lead の監査） 要確認（stale?）: `$!` の読み取り専用は core-7（a7945a9）で済み（done.md） 確認 2026-11-29: `begin; $! = 1; rescue Exception => e; e.class; end` が master と同じ（b7）。a7945a9（core-7）。
- [x] rubyharness の `t/hand/` に `syntax_check_warnings_tmp_*.rb` が 4 本残っていて、テストとして拾われている（共有の harness の話。先頭の user 依頼の ENOENT の件と同じ根） 要確認（stale?）: `run_specs.rb` の修正は rubyharness f5d95a2（先頭の user 依頼の項、done.md）。`syntax_check_warnings_tmp_*.rb` が今も集まるかは未確認 確認 2026-11-29: rubyharness の `tools/run_specs.rb:56` が `_tmp_\d+.rb` を除く（47 行目の項と同じ確認）。`t/hand` に 9 本は残るが拾われない。f5d95a2（rubyharness の commit）。
- [x] rescue したときに `$!` が設定されない（`pattern_outer_bind_deconstruct_cache` はこれだけで落ちる。core-3 の残りの「`rescue` 修飾子などが `$!` を設定しない」と同じ） 要確認（stale?）: rescue の `$!` は core-6（3b14721）で済み（done.md） 確認 2026-11-29: `begin; raise "z"; rescue; $!.message; end` と `(raise "m" rescue $!.message)` が master と同じ（b8, b21）。3b14721（core-6）。
- [x] `respond_to?` が `respond_to_missing?` を見ない（`pattern_respond_to_missing_1024`） 要確認（stale?）: `respond_to_missing?` は core-6（758877e）で済み（done.md） 確認 2026-11-29: `def o.respond_to_missing?` を持つ object の `respond_to?(:foo)` が master と同じ（b9）。758877e（core-6）。
- [x] `NoMatchingPatternKeyError#key` は key が無いとき nil を返す（CRuby は ArgumentError） 要確認（stale?）: `NoMatchingPatternKeyError#key` は core-6（468bcfc）で済み（done.md） 確認 2026-11-29: `{a: 1} => {b:}` の `NoMatchingPatternKeyError#key`（b10）と `NoMatchingPatternKeyError.new("x").key` の ArgumentError（b11）が master と同じ。468bcfc（core-6）。
- [x] （core-5 の残り の一部）パターンのファイルの次の止まりどころ（範囲外）: Struct、Float、Regexp、`Exception#backtrace`、`Module.new` 確認 2026-11-29: Struct（a19）、Float の `round(2)`（c10）、Regexp の `"abc" =~ /b/`（a30）、`e.backtrace`（b50）、`Module.new { def zz; 1; end }.instance_methods`（c42）が master と同じ。
- [x] （core-4 の残り の一部）可視性は二項演算子の遅い経路 確認 2026-11-29: private な `+` を持つクラスの `V1.new + 1` の NoMethodError の文面が master と同じ（b14）。5520788（core-6）。
- [x] （core-4 の残り の一部）この辺りのテストの次の止まりどころは範囲外の builtin: `private_instance_methods`、`instance_method`、`method`、`define_method`、`extend`、`class_eval`、`$!` 確認 2026-11-29: スニペットが master と一致（a13, c18, b59, b57, a16, c19, b8）。
- [x] メソッドの中で作った Proc の中の `yield` / `g(...)` からメソッドのブロックが見えない（`ProcData` が外側のブロックを持たない。下の P2「外に出た Proc の中の `yield`」と同じ） 要確認（stale?）: Proc の中の `yield` は core-4（bc4bbea）で済み（done.md）
  - 重複: 外に出た Proc の中の `yield`（P2） 確認 2026-11-29: `def py; proc { yield }; end; py { 7 }.call` が master と同じ（b24）。bc4bbea（core-4）。
- [x] ブロックの中の引数なし `super`（5 ファイル）。引数なし `super` と、分解する仮引数 / `it` の組み合わせ 要確認（stale?）: ブロックの中の引数なし `super` は core-4（082a2d5）で済み（done.md）
  - 重複: 引数なしの `super` はメソッド本体の中だけ（P2） 確認 2026-11-29: `class ZB < ZA; def m(x); [1].map { super }; end; end` の `ZB.new.m(4)` が master と同じ（b25）。082a2d5（core-4）。
- [x] splat でない `f(**h)` で `h` が空のとき、`{}` を位置引数として渡す（CRuby は何も渡さない。splat の経路だけ直した） 要確認（stale?）: 空の `**h` は core-6（f33b345）で済み（done.md） 確認 2026-11-29: `def ek(*a); a; end; ek(**{})` と `def ek2(a = 5, **k)` に `**{}`（b17, b18）が master と同じ。f33b345（core-6）。
- [x] 多重代入・仮引数の分解の右辺に `to_ary` を呼ばない 要確認（stale?）: `to_array` が `to_ary` を呼ぶのは core-6（bc1c7f9）で済み（done.md） 確認 2026-11-29: `a, b = o`（`o.to_ary` を持つ object）が master と同じ（b19）。bc1c7f9（core-6）。
- [x] クラス変数の "is overtaken" の RuntimeError が無い 要確認（stale?）: クラス変数の 'is overtaken' は core-6（6c21ba2）で済み（done.md） 確認 2026-11-29: `class CV2 < CV1; @@z = 1; end; class CV1; @@z = 2; end; CV2.z` が master と同じ（b20）。6c21ba2（core-6）。
- [x] `rescue` 修飾子などが `$!` を設定しない 要確認（stale?）: `$!` の設定は core-6（3b14721）で済み（done.md） 確認 2026-11-29: `(raise "m" rescue $!.message)` が master と同じ（b21）。3b14721（core-6）。
- [x] `alias $a $b`（該当 2 ファイルは `$0`、`$;` の別名で、特殊なグローバルの別名の表が要る） 要確認（stale?）: `alias $a $b` は core-8（b2e5526）で済み（done.md）
  - 重複: core-1 の残りの `alias $a $b` 確認 2026-11-29: `alias $b1 $a1` が master と同じ（b1）。b2e5526（core-8）。
- [x] （core-3 の残り の一部）why.rb の次の上位（core-3 の後）: `def` の中の `def` 15、`undef` 15、CaseMatchNode 13 確認 2026-11-29: `def a; def b; 9; end; end`（b26）、`undef x`（b27）、`case [1, 2]; in [a, b]`（b40）が master と同じ。f3aa320・900caeb・9291161。
- [x] `super` からのキーワード引数、`f(*a, k: 1)`、ブロックの `**{}`（CRuby は空の Hash を落とす）はまだ正しくない
  - 重複: キーワード引数は Ruby 2 に近い形（P2）
  - 要確認（stale?）: `f(*a, k: 1)` は core-3 の 0bfd225、`super` のキーワードは 9c6a003 で入った（`docs/done.md`）。ブロックの `**{}` は未確認 確認 2026-11-29: `fk(*[1, 2], k: 1)`（b30）、`super` からのキーワード（b31）、ブロックの `yield({})` と `yield(**h)` を `|*a, **kw|` / `|*a|` で受ける（b33, b34）が master と同じ。0bfd225・9c6a003（core-3）。
- [x] 引数の分解（`|a, (b, c)|`、`def f(*a, (b, c))`、MultiTargetNode、25 ファイル）、`...` の転送（ForwardingParameterNode、12 ファイル）、匿名の `*` / `**` 引数
  - 要確認（stale?）: 引数の分解は b6df9eb、`...` の転送は 9c6a003、匿名の `*` / `**` は 0bfd225 で core-3 に入った（`docs/done.md`、`docs/current_goals.md` の「済み」） 確認 2026-11-29: `|a, (b, c)|`（b35）、`def fw(...); fk(...); end`（b36）、`def an(*, **); fk(*, **); end`（b37）が master と同じ。b6df9eb・9c6a003・0bfd225（core-3）。
- [x] `def` の中の `def`（12 ファイル。下の P2 の項目と同じ） 要確認（stale?）: `def` の中の `def` は core-4（f3aa320）で済み（done.md）
  - 重複: `def` の中の `def`（P2） 確認 2026-11-29: `class DD; def a; def b; 9; end; end; end; d = DD.new; d.a; d.b` が master と同じ（b26）。f3aa320（core-4）。
- [x] `private` / `public`（17 ファイル）と `alias_method`（12 ファイル）。可視性が無いので、private な `m` への `defined?(obj.m)` が "method" になる（CRuby は nil） 要確認（stale?）: `private` / `public` / `alias_method` は core-4（d9d0d48、8b9ab58）で済み（done.md）
  - 重複: `extend`、`prepend`、`alias`、`undef`、`private` などの可視性（P1） 確認 2026-11-29: `private` / `alias_method`（b28, b29）と private な `m` への `defined?(DP.new.m)`（d6）が master と同じ。d9d0d48・8b9ab58（core-4）。
- [x] `alias $a $b`（2 ファイル）、`__dir__`（約 17 ファイル。CRuby ではメソッド）、`$x += 1`（GlobalVariableOperatorWriteNode、7 ファイル） 要確認（stale?）: `__dir__` は req-1（65669b8）で入り、`alias $a $b` は core-8（b2e5526）で済み（done.md）
  - 重複: core-3 の残りの `alias $a $b`
  - 要確認（stale?）: `$x += 1` は f818ba4（core-3、`$x op= v`）で入った（`docs/done.md`） 確認 2026-11-29: `alias $b1 $a1`（b1）、`__dir__.class`（b39）、`$g7 += 1`（b38）が master と同じ。b2e5526・65669b8（req-1）・f818ba4（core-3）。
- [x] （core-1 の残り の一部）`docs/bassan.html` の表に `singleton_class` と `get_constant_from` が無い（core-1 より前から）。見出しの「jissan commit 7a9f37f / 命令 31 種」 確認 2026-11-29: docs/bassan.html に両方の行がある（165, 183 行）、「7a9f37f」「31 種」は grep 0 件、`ruby tools/check_bassan_doc.rb` は instructions in code: 59, rows in doc: 59。2d3f149（doc-1）。
- [x] **`extend`、`prepend`、`alias`、`undef`、`private` などの可視性** `[P1][M]`: `alias new old` は済み（1afa0f8）。残りは未対応。
  （2026-11-27 に確認: `alias` は `not supported yet: AliasMethodNode`、`undef` は `UndefNode`、`extend` / `private` は
  NoMethodError。`prepend` は Array のものだけ）
  （要確認（stale?）: `alias` は `docs/current_goals.md` の「済み」と `docs/done.md` の core-1（1afa0f8）で済み。上の「`alias` は
  `not supported yet`」の確認は core-1 より前。残りは `undef`・`extend`・`prepend`・可視性。
  重複: 「core-1 の残り」の `private` / `public`・`alias_method`）
  （要確認（stale?）: `undef`・可視性は core-4（merge 69be3eb）、`extend` は core-8（b2e5526）、`prepend` は core-9（fe2846d）で入った（done.md）。全部済みの疑い） 確認 2026-11-29: `undef`（b27）、`private`（b28）、`alias_method`（b29）、`extend`（a16）、`prepend`（a17）、`alias $b1 $a1`（b1）が master と同じ。
- [x] **ブロックの残り** `[P1][M]`: `redo`、引数の分解、省略可能引数・`*rest` を持つブロック、`while` の値付き `break` / `next` が無い。
  `redo`、引数の分解（`|a, (b, c)|`）、省略可能引数・`*rest` を持つブロック、
  配列 1 個の自動展開（Array が要る）、`while` の `break` / `next` に値を付けること。
  （要確認（stale?）: 「配列 1 個の自動展開」は `27f2e2e`「block argument spreading」で入っているはず。
  `|(a, b)|` は MultiTargetNode で未対応 → 20 ファイル）
  （要確認（stale?）: `while` の `break v` / `next v` と `redo` は core-6（merge e5b92bc、3c14d6b）で入った（done.md）。全部済みの疑い）
  （要確認（stale?）: `docs/current_goals.md` の「済み」に「ネストした多重代入・引数の分解」（core-3、b6df9eb）と
  省略可能引数・`*rest` だけのブロックの Array 展開（core-2、67b1a8c）がある。`|(a, b)|` の「未対応」と、
  省略可能引数・`*rest` を持つブロックは済んでいそう。`redo`、`while` の値付き `break` / `next` は未確認） 確認 2026-11-29: `redo`（d7）、`|a, (b, c)|`（b35）、`|a, b = 3|` と `|*a|`（b45, b46）、`while` の `break i`（b41）が master と同じ。3c14d6b・b6df9eb・67b1a8c。
- [x] **多重代入、文字列補間、`when *list`、`case ... in`（パターンマッチ）** `[P1][M]`: 一部は済みの疑い。
  （要確認（stale?）: 多重代入（`a, b = b, a`、`x, *y = ...`）と文字列補間（`"a#{1+1}b"`）は 2026-11-27 に CRuby master と
  出力が一致した（`27f2e2e`、`compile.rs` の `MultiWriteNode` / `InterpolatedStringNode`）。`*z, w = ...` は
  `targets after *rest` で未対応。`when *list` は `not supported yet: when *list`、`case ... in` は未対応）
  （要確認（stale?）: `*r` の後の左辺は b6df9eb（命令 `array_post`）、`when *list` は 0bfd225（命令 `checkmatch`）で
  core-3 に入った（`docs/done.md`）。残りは `case ... in`（CaseMatchNode、13 ファイル）だけのはず）
  （要確認（stale?）: `case ... in` は core-5（merge 1e98dda、9291161）で入った（done.md）。全部済みの疑い） 確認 2026-11-29: `a, b = b, a; x, *y = ...; *z, w = ...`（b43）、`"a2b"`（b44）、`when *l`（b42）、`case [1, 2]; in [a, b]`（b40）が master と同じ。
- [x] **`def` の中の `def`** `[P2][S][推定]`: いまはコンパイルエラーにしている（定義先のクラスが静的に決まらない）。
  重複: 「core-2 の残り」「core-3 の残り」の `def` の中の `def` 要確認（stale?）: `def` の中の `def` は core-4（f3aa320）で済み（done.md） 確認 2026-11-29: `def a; def b; 9; end; end` が master と同じ（b26）。f3aa320（core-4）。
- [x] **外に出た Proc の中の `yield`** `[P2][M][推定]`: `proc { yield }` が LocalJumpError になる（CRuby は呼び出し元メソッドの block を呼ぶ）。
  Proc に作られたメソッドの block を持たせていないので、
  `proc { yield }` を呼ぶと LocalJumpError になる（CRuby はそのメソッドの block を呼ぶ）。
  重複: 「core-3 の残り」の外に出た Proc の中の `yield` 要確認（stale?）: Proc の中の `yield` は core-4（bc4bbea）で済み（done.md） 確認 2026-11-29: `def py; proc { yield }; end; py { 7 }.call` が master と同じ（b24）。bc4bbea（core-4）。
- [x] （Proc の残り の一部）`define_method`、`instance_exec` / `instance_eval`、`Method` オブジェクト（`method(:f)`） 確認 2026-11-29: `class DM; define_method(:q) { 5 }; end`（b57）、`3.instance_exec(2) { |x| self + x }`（b58）、`1.instance_eval { self + 1 }`（t9）、`1.method(:+).call(2)`（b59）が master と同じ。fe2846d・74542a6。
- [x] **キーワード引数は Ruby 2 に近い形** `[P2][L][推定]`: `super`・`yield`・`f(*a, k: 1)` のキーワード引数が位置引数の Hash になる。
  呼び出し側の `k: v` は末尾の Hash 引数（Args.kw の印つき）
  で、受ける側は隠れた最後の引数で受けて先頭で分配する。`super` と `yield` からの
  キーワード引数、`f(*a, k: 1)`（splat と併用）は印が付かず、位置引数の Hash になる。
  重複: 「core-2 の残り」の `super` からのキーワード引数・`f(*a, k: 1)`
  （要確認（stale?）: `yield` は e2b941d（core-2）、`f(*a, k: 1)` は 0bfd225、`super` は 9c6a003（core-3）で入った（`docs/done.md`）。
  どれも CRuby と一致するかは未確認） 確認 2026-11-29: `fk(*[1, 2], k: 1)`（b30）、`super` のキーワード（b31）、`yield 1, k: 2` を `|a, k: 0|` で受ける（b32）が master と同じ。e2b941d・0bfd225・9c6a003。
- [x] （特異クラスの残り の一部）元の見出し「特異クラスの特異クラス、`singleton_class` などが無い。」のうち 特異クラスの特異クラス（`class << self; class << self`）は NotImplementedError。`singleton_class` / `define_singleton_method` / `singleton_methods` は未実装。 確認 2026-11-29: `o.singleton_class.singleton_class.class`（a14）と `[o.singleton_methods, o.singleton_class.class]`（b60）が master と同じ。fe2846d・983875e。
- [x] （定数の残り の一部）元の見出し「`const_get` 系、`A::B ||= v` などが無い。」のうち `Module#const_get` / `const_set`、`A::B ||= v` などの演算代入（ConstantPath*WriteNode）、多重代入の `A::B` 先（ConstantPathTargetNode）、定数の再代入の警告、`X = Class.new` で名前が付くこと。 確認 2026-11-29: `Object.const_get(:String)`（b61）、`const_set`（b62）、`AB1::Q ||= 3`（b63）、`AB2::A, AB2::B = 1, 2`（b64）、`XC = Class.new; XC.name`（b65）、`$VERBOSE = false` での再代入の警告（c23）が master と同じ。b2e5526・oc-2・oc-3・983875e。
- [x] **引数なしの `super` はメソッド本体の中だけ** `[P2][M][推定]`: ブロックの中では未対応。
  （ブロックの中では未対応）
  重複: 「core-3 の残り」のブロックの中の引数なし `super` 要確認（stale?）: ブロックの中の引数なし `super` は core-4（082a2d5）で済み（done.md） 確認 2026-11-29: `class ZB < ZA; def m(x); [1].map { super }; end; end` の `ZB.new.m(4)` が master と同じ（b25）。082a2d5（core-4）。
- [x] **`raise "msg"`、`e.message`、`e.backtrace`** `[P2][M]`: `e.backtrace` が無い。
  String と backtrace が要る。
  （要確認（stale?）: `raise "boom"` と `e.message` は 2026-11-27 に CRuby master と一致した（String は `c879b0d` で
  入っている）。`e.backtrace` は NoMethodError のまま。「例外の表示」の最後の項目と対） 要確認（stale?）: `Exception#backtrace` は core-9（fe2846d）で入った（done.md） 確認 2026-11-29: `begin; raise "boom"; rescue => e; [e.message, e.backtrace.class]; end` が master と同じ（b50）。fe2846d（core-9）。
- [x] （ヒープオブジェクトと GC の一部）元の見出し「残りは Symbol（動的）・Float・Bignum。」、本文「String、Array、Hash、Symbol（動的）、Float、Bignum。」のうち String、Array、Hash、Float。元の括弧書き: （要確認（stale?）: String・Array・Hash は入っている（`c879b0d`、`27f2e2e`、`6bac514`、`crates/garuby/src/heap.rs` / `array.rs` / `hash.rs`）。GC も `c28a06e`、`e395e39` で入っている。残るのは Symbol（動的）・Float・Bignum。 `2**100` は `Bignum is not implemented` の NotImplementedError、`1.0` は FloatNode で未対応） 確認 2026-11-29: `class UP; attr_accessor :a ...; UP.new(3).a`（b48）、`1.5e300`（c14）が master と同じ。`crates/garuby/src/heap.rs` / `array.rs` / `hash.rs`、c879b0d・27f2e2e・6bac514・fl-1（108236c）。
- [x] **ユーザ定義クラスのインスタンス** `[P2][S]`: 要確認（stale?）。
  ヒープが要る。いまインスタンスを持てるのは
  例外クラスだけ。
  （要確認（stale?）: `c879b0d` でインスタンス変数・`attr_*` を持つオブジェクトがヒープに入り、2026-11-27 に
  `class P; attr_accessor :a; def initialize(a) ...` が CRuby master と一致した） 確認 2026-11-29: `class UP; attr_accessor :a; def initialize(a); @a = a; end; end; UP.new(3).a` が master と同じ（b48）。c879b0d。
- [x] （Hash の default proc の一部）`fetch`。 確認 2026-11-29: `{a: 1}.fetch(:a)` が master と同じ（b49）。crates/garuby/src/hash.rs:287。
- [x] **`p` に複数引数** `[P2][S]`: 要確認（stale?）。
  Array を返すので未対応。
  （要確認（stale?）: `p a, b` は 2026-11-27 に CRuby master と一致した。Array は入っている） 確認 2026-11-29: `p 1, 2` が master と同じ（b47）。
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
- [x] （heap1-newheap 2026-12-22、docs/heap2.md の H1a）新しい heap をインタプリタに未接続の module `crates/garuby/src/heap2/` として作った（`value.rs`・`mem.rs`・`object.rs`・`gc.rs`・`tests.rs`。H1b で `heap/` に改名）: `mmap` の space（release は semispace 2 つ、検査モードは毎回新しい範囲で抜けた範囲を `PROT_NONE`、Miri 用に `std::alloc`）、16 バイトの `repr(C)` header と `offset_of!` の定数、Plain（inline slot と `EXT`、copy で inline に戻す）・Array / String（payload block を同じ bump で後ろに、4 KiB 以上は large list）・Env・in-line の種類・`EXTERNAL`、Cheney（`start` / `forward` / `drain` / `reached` / `finish`）、identity は 32 bit で最初に聞かれたとき、SIGSEGV handler（「a stale reference 0x… of collection N (now M)」、ヒープの外の fault は前の handler へ）。`unsafe` は 19 キーワード（docs/unsafe.md 4 章、`grep -rn unsafe crates/*/src | wc -l` 29 → 70）。`cargo test -p garuby --lib heap2::` 15 本（debug と release）。churn 39.0 命令 / Array（関門 60、モデル 36.0）、binary_trees 型 132.5 命令 / node（モデル 80.3、関門なし）。`p 1` は 17,585,979 命令（接続していないので変わらない）。Miri は流していない（todo）。
- [x] （enum-2 2026-12-16）`cov_enum114_1130.rb` の CRuby との差の残り（enum-1 2026-12-16、4630 行中 39 行）: (1) `Enumerator#each` が 1 回の yield の複数の値を Array 1 つにまとめて block へ渡す（prelude.rb `__each0`）。`[5, 6].each_with_index.map { _1 }` は CRuby が `[5, 6]`、garuby が `[[5, 0], [6, 1]]`（`with_index` / `with_object` / `Enumerator.new { |y| y.yield 1, 2 }` の `map` `to_a` `to_h` `sum` `tally` `first` も同じ種類）。(2) `Enumerator::Chain` と `Enumerator.product` の `each_with_object` `each_with_index` `with_object`（CRuby は TypeError "wrong argument type chain (expected enumerator)" / "…product…"。`chain:m22` `prod:m21 m22 m45 m66`）、(3) `Enumerator.produce` の inspect は `Enumerator::Producer`（garuby は `Generator`）、(4) Lazy の `next` の StopIteration#result（CRuby は nil、garuby は元の each の戻り値。`lzy:s32`）。再現は `diff <(ruby ~/ruby/rubyharness/t/hand/cov_enum114_1130.rb) <(garuby …)`
  - 直した（docs/enumerator.md）: (1) `Enumerator#each` は block に値をそのまま渡し、Enumerable の Ruby の実装（prelude.rb・ext.rb・late.rb）は CRuby の enum.c に合わせて、まとめるもの（`|__pv|`）とそのまま渡すもの（`|__mv|`: `map`・`flat_map`・`filter_map`・`count { }`・`any?` / `all?` / `none?` / `one?`・`find_index { }`・`take_while`・`uniq { }`）に分けた。印は block の引数の名前（prelude と `<internal:...>` だけ）で、VM の `enter_block` が引数 1 つでないときだけ Array にまとめる（`|__mv|` はフレームの `blk` を `VALUES_BLOCK` にして `yield` で広げ直す）。Lazy の `map` などもそのまま渡す。`Enumerator#each_with_index` の値は each の戻り値、Lazy の `each_with_index { }` は eager、Lazy の `with_index` は 2 つの値で yield、`Enumerator::Product#each` の blockless は Enumerator、`Enumerable#compact`、`Hash#sum` の block 無し（LocalJumpError だった）、late.rb を 2 度読まない（lazy.rb の alias が stub を持つ）。(2) Chain / Product の `each_with_index` `each_with_object` `with_index` `with_object` は block 付きで TypeError（Chain の blockless は `to_enum(:each)` の）、(3) `Enumerator.produce` の inspect は `Enumerator::Producer`、(4) `lzy:s32` は enum-1 の時点で一致していた。`cov_enum114_1130.rb` の CRuby との差: actual 78 行、expected 0 → 4 行（`chain:m54` の 2 行、todo）。ほかの enumerator の hand test（`ls t/hand | grep -i enum` の 106 本）で差の行が増えたものは無く、減ったもの: `cov_enum74_1129` 1288 → 880、`cov_enumearly216_1130` 450 → 58、`hash_block_enum2_1125y` 684 → 250、`enum_each_pack_1123p` 46 → 4、`enumerable_gather` 12・`enumerable_gather2` 8・`enumerable_multivalue_gather` 28・`enumerable_tally_gather` 4・`enumerator_multi_yield` 16 → 0 ほか。テスト `enum_multi_values.rb`。命令数は docs/enumerator.md（起動 +22K、Optcarrot −0.07 %）
- [x] `[P3][M]` （gates-1 2026-12-16）要旨: 死んだオブジェクトの singleton class が `Vm::classes` から消えない。`[].extend(m)`・`define_singleton_method`・`def o.x` のたびに Class が 1 つ増え、`collect_heap`（vm.rs）は割り当てごとの collection のたびに全 Class の constants / ivars / cvars を走査するので、collection の費用が生成した singleton の数に比例する（CRuby は singleton class も回収する）。`weak_side_tables.rb` の `20.times { 3000.times { …; [].extend(m) … }; GC.start }` を GARUBY_GC_STRESS=1 で: 反復 1 / 4 / 8 回 → 0.44 / 4.15 / 14.97 s（GC 18,774 / 72,774 / 144,774 回、最後の live は 289 object のままで live set は育たない）、perf で `Vm::collect_heap` 自身が 82.5 %（Collector::forward・drain は 12 %）。通常は 3,034 object・0 collection で速い。直し方の案: 空の singleton（constants / ivars / cvars が空）を走査から外す索引（`Class` への値の書き込み口約 30 か所を通す）か、届かない object の singleton を回収して ClassId を使い回す（GC の rooting の設計に触るので opus）。それまで `weak_side_tables.rb` は tools/known-hangs-stress.list。 結果（sclass-gc-1 2026-12-16）: 死んだ object の singleton class（とその上の singleton class、family）を GC で解放し、slot を次の singleton class に使い回す（vm.rs `collect_heap`、新しい `sclass_gc.rs`、設計と採らなかった案は docs/gc.md「Singleton classes」）。sweep する collection では family の constants / ivars / cvars・`define_method` の Proc を root にせず、class 値・コピーした object の class と Proc / Binding / Method / Exception の中の ClassId と cref・全 context の frame と block・family の外のメソッド表の項目が印を付けた family だけを Fiber と同じ不動点でたどる。解放のときに `serial` と CONST_SERIAL を上げる。sweep は前回残った数だけ新しく作られたとき（最低 64、STRESS では 1）。`weak_side_tables.rb` は STRESS で 20 周 4.4 s（以前は 8 周で 14.97 s）、tools/known-hangs-stress.list から外した。60,000 個作って捨てても slot は 279（STRESS）。テスト `tests/rb/sclass_gc.rb`、`dead_singleton_classes_are_released`（tests/run.rs）。
- [x] `[P2][M]` 要旨: 止めたままの Fiber を回収しない（stress-3 2026-12-16 の観測）。`200.times { e = [1,2,3].each; e.next }` は STRESS で live が 1636 object（1 回 8 個、`loop { e.next }` で最後まで回すと 44 個）。`cov_enum114_1130.rb` は live 41,000 object・GC 239,000 回で load 7 でも 106 s（tools/known-hangs-stress.list）。直し方は、Fiber object と block を根にしない弱い扱い（Fiber object が届かなければ context を捨てる）。GC の rooting の設計に触るので opus で（fiber_pool_reuse_1122 / fiber_suspended_weak_1120 も同じ原因の可能性） → fiber-gc-1（2026-12-16）: Fiber object が届いた Fiber だけ文脈と block をたどり、届かないものは文脈と機械スタックを捨てて添字を使い回す（docs/gc.md「Fibers」）。同じ例は live 40 object、20 万回で RSS 2.9 GB → 54 MB、`cov_enum114_1130.rb` は STRESS で 1.7 s（known-hangs-stress から外した）、`fiber_suspended_weak_1120` 258 → 55 s・`fiber_pool_reuse_1122` 884 → 70 s（どちらも Thread#value が無く素でも違うので list に残す）。

- [x] **safepoint 方式との比較** `[P3][L]`（閉じた 2026-11-27: user の判断で feature `gc_at_safepoint` を消した。案は ideas に未計測のまま残す。下の「ファイルが無い」は誤り: `~/ruby/src/ideas/idea/gc-at-safepoint-not-alloc.md` はある）: `gc_at_safepoint` feature の速さを測る。
  既定は ASTro / ASTrust と同じ割り当て時 GC。`gc_at_safepoint`
  feature で safepoint 方式にできる（builtin は両方で正しい規約で書く）。どれだけ速くなるかを
  将来測る（`~/ruby/src/ideas/idea/gc-at-safepoint-not-alloc.md`）。
  （2026-11-27 に確認: `~/ruby/src/ideas/idea/` に `gc-at-safepoint-not-alloc.md` は無い。`ideas/` 以下に `garuby-*` は
  `measuring/garuby-release-lto.md` と `shipped/garuby-linear-code.md` だけ。要確認（stale?））

## インタプリタ

- [x] **control frame stack** `[P1][L]`: Ruby の 1 呼び出しが Rust の 1 再帰で、backtrace・非局所脱出・Fiber・deopt の土台がない。
  Ruby の 1 呼び出しが Rust の 1 再帰。深さ 10,000 で
  `SystemStackError`、1 GB のスタックのスレッドで動かしている。backtrace、非局所脱出、
  Fiber、deopt の土台になるので早めに。 要確認（stale?）: control frame stack は cfs（merge 72135bb）で済み（done.md）。残りの項目は上の「control frame stack の残り」 確認 2026-11-29: `Vm::frames` 相当のフレームの列（`self.ec.frames`）と `MAX_FRAMES = 10_000`（crates/garuby/src/vm.rs:279、1407 で検査）がある。raise 後の backtrace がスクリプトの再 raise でも CRuby と同じ（t4）。72135bb（merge cfs）。残りの項目は todo.md の「control frame stack の残り」に別にある。
- [x] **builtin からの呼び出し** `[P3][S][推定]`: 要確認（stale?）。
  `Object#!=` が `==` を呼ぶときのフレーム位置を
  `builtin_top` で渡している。control frame stack を入れるときに整理する。
  （要確認（stale?）: `grep builtin_top crates/garuby/src` が 0 件。名前が変わったか、もう無い） 確認 2026-11-29: `grep -rn builtin_top crates` が 0 件。`class X; def ==(o); raise "q"; end; end; X.new != 1` の backtrace が master と同じ（t6）。cfs（72135bb）の後の形。
- [x] **例外オブジェクトの表が解放されない** `[P3][S][推定]`: 要確認（stale?）。
  `Vm::exceptions` は増える一方。
  ヒープオブジェクトにするまでの仮置き。ブロックからの `break` / `return` も、`ensure` を
  通るたびに 1 項目増える（`ensure` の handler が値として受け取るため）。
  （要確認（stale?）: `Vm::exceptions` というフィールドが `crates/garuby/src/vm.rs` に無い。`c879b0d` で例外は
  ヒープ上（`heap.rs` の `Body::Exception`）になっている） 確認 2026-11-29: `Vm::exceptions` は crates/garuby/src/vm.rs に無く（grep はコメント 1 行のみ）、例外は `heap.rs` の `Body::Exception`（150 行・198 行）でヒープ上にある。c879b0d。GC で解放されるかを増える一方の負荷で測ってはいない。

## 例外の表示

- [x] **backtrace は例外が抜けてきたフレームだけ** `[P2][L]`: CRuby は raise の時点のスタック全体で、rescue して別フレームで raise し直すと違う。
  CRuby は raise の時点のスタック全体。
  rescue して変数に入れておき、別のフレームで raise し直すと違いが出る。`e.backtrace` は
  Array / String が要るので未対応。
  （要確認（stale?）: Array / String は入っている。`e.backtrace` 自体は未対応のまま（2026-11-27 に確認）。
  「Ruby の機能」の `e.backtrace` の項目と対） 要確認（stale?）: raise の時点の backtrace は cfs（72135bb）で入り、`Exception#backtrace` は core-9 で入った（done.md） 確認 2026-11-29: `def r1; raise "a"; end; def r2; r1; end` を rescue で保存して別のメソッドで raise し直した backtrace が master と同じ（t4。`[r1, r2, <main>:4]`）。72135bb（cfs）。

## 計測
- [x] `[P1][M]` opt-8（2026-12-10、`~/ruby/src/trials/2026-12-10-garuby-opt8/`、base dcd0b5a、開発機の命令数、3 回の最小）。opt-6 (d) の素のブロックへの `yield` の速い経路と opt-7 (e) の GC stress の下の定数の cache を含む。d4b05f8 `send(:name)` の method を (class, name) の直接写像の cache から（Optcarrot −1.11 %）、2c5029f `enter_block_fast`（素のブロックを固定の store で積む。`yield` は `opt_op` から、Rust からのブロック呼び出しも。yield −20.05 %、each −19.51 %、times −16.11 %、map −9.52 %）、2cb4cff GC は heap object で埋めた定数の cache があったときだけ cache を無効にする（opt-7 (e)）、b3fd267 `if` / `unless` の `&&` / `||` / `(x)` を部分ごとに分岐（−0.83 %）、b9a032e その検査を `collect_heap` の外に（stress の array.rb +0.49 % を戻した）、3188583 `send(:name, ...)` / `send(*a)` の素のメソッドを `call_site` 無しで積む（−0.89 %）、4a09bf8 `attr_reader` の shape と slot を呼び出しの cache に（1 回 252 → 167 命令）、62d56d5 builtin の素の呼び出しを `send_slow` 無しで（−0.46 %）、7b5fd63 send の唯一の引数の `*x` の Array を写さない（CRuby の `splatarray false`、−2.43 %）。Optcarrot `-f 180` 52.93G → 49.19G（−7.07 %、294.0M → 273.3M / フレーム、checksum 59662）。fib / tak / gcd / while / 空の while / call0 / call1 / ivar は各段で ±0.04 % 以内。yield は s4b の 2.094G から s8 の 2.144G へ +2.4 %（base より −18.13 %。todo の opt-8 の項）。BASSAN の `Insn` は変えていない（`Op::SplatArray` に 3 つ目の operand）、`unsafe` 29 のまま。関門: 旧 dcd0b5a と新 7b5fd63 の binary を同じ rubyharness で続けて流した。make test は category ごとの PASS / FAIL と一覧が同じ（TOTAL 133997 / 749737、WCRASH fiber_deep_nest_1206、REFTO uniprop_forms_1125p2）。make test STRESS=1（GC.count で stress を確かめた）は旧 TIMEOUT 6・新 7 で、違いは cov_enum114_1130（新だけ timeout、opt-7 で境目と分かっていたもの）。単独の stress では両方とも同じ出力で、命令数は旧 378.26G・新 376.72G（−0.41 %）。cargo build --release・cargo test（debug、GARUBY_NO_OPT=1 の回も）・cargo test --release は警告 0 で通った。sp4 の時間は未測定。
- [x] `[P1][M]` opt-7（2026-12-10、`~/ruby/src/trials/2026-12-10-garuby-opt7/`、base bab8e58、開発機の命令数、3 回の最小）。案 7（ivar の cache を命令の中に）を含む。440f886 `lit nil` の値が 1 つの register を共有して出さない（Optcarrot −0.51 %）、e610150 `get_constant` の inline cache（大域の serial で検査）と定数表の FxHash（−1.83 %）、fd11f85 `send_op` の速い呼び出しを `class_of`・`reserve`・site 無しに（−2.92 %、fib −6.79 %・call0 −6.48 %）、610d9f3 `get_instance_variable` の cache を op の中に（`Code::ops` は `Cell<Op>`、名前は `Code::ivar_names`、−3.18 %）、b07946d 持っている slot への `set_instance_variable` も op の中に（−1.10 %）。Optcarrot `-f 180` 58.29G → 52.93G（−9.21 %、323.9M → 294.0M / フレーム）。while・空の while・times・each は +0.02 % 以内。BASSAN の `Insn` は変えていない（`Op` だけ）、`unsafe` 29 のまま。関門: 旧 bab8e58 と新 b07946d の binary を同じ rubyharness で続けて流した。make test は category ごとの PASS / FAIL と WCRASH・REF_TIMEOUT の一覧が同じ（TOTAL 133997 / 749175、WCRASH fiber_deep_nest_1206、REFTO uniprop_forms_1125p2）。make test STRESS=1（GC.count で stress を確かめた）は旧 TIMEOUT 6・新 5 で、違いは cov_enum114_1130（旧だけ timeout）。単独では両方とも同じ出力で、GC stress の命令数は 旧 376.10G・新 378.25G（+0.57 %。GC のたびに定数の serial を進めるので stress では定数の cache が毎回外れて埋め直すと推定、未確認）。約 100 s で timeout（120 s）の境目（開発機の負荷 20〜32 で壁時計は当てにならない）。cargo build --release・cargo test（debug、GARUBY_NO_OPT=1 の回も）・cargo test --release は警告 0 で通った。sp4 の時間は未測定。
- [x] ivar-2 (b)（2026-12-10、`~/ruby/src/trials/2026-12-10-garuby-ivar2/`、opt-6 の残りの (b)）: get/set_instance_variable の hit でレジスタの境界検査を 1 回にした（`r[..=d]`、hit 32 → 30 命令、Optcarrot −1.05 %）、compiler が同じ block の中の ivar の読み・書きを後の読みに転送する（`Insn::keeps_ivars` の命令だけを挟むとき、docs/ivar.md「Forwarding」、Optcarrot さらに −1.13 %、`wait_one_clock` の 2 回目の `@hclk` が消えた）。fib / tak / while / call は ±0.00 %。Optcarrot -f 180: 59.58G → 58.29G 命令（1 frame 331.0M → 323.9M）

- [x] `[P1][S]` opt-6（2026-12-10、`~/ruby/src/trials/2026-12-10-garuby-opt6/`）: 25af58d で Optcarrot を数え直し、f74eec4 で `lower` が読まれない `lit`（読まれない parameter への edge の引数だけのもの。render_pixel の `if` の値の `lit nil` 10.7M）を出さないようにした。Optcarrot `-f 180` 60.22G → 59.58G 命令（−1.05 %）、ほかのベンチは ±0.01 % 以内。関門（旧と新を同じ harness で続けて）は README。残りは todo.md の opt-6 の項
- [x] `[P1][M]` ivar を shape と inline cache にし、`get/set_instance_variable` の hit を `run` に（lead の profile で `get_ivar` + `set_ivar` が命令数の 25 %）。agent ivar-1、2026-12-09。docs/ivar.md。Optcarrot `-f 180` の命令数 −45.48 %（checksum 59662）、fib / tak / while / gcd は ±0.00 %、`Kernel#remove_instance_variable` を足した（rubyharness CAT=ivar PASS 50 → 87）。全体の `make test` PASS 121958 → 122044、STRESS PASS 117852 → 117920（GC.count 332 で stress が効いていることを確かめた）。STRESS の timeout は 6 → 7（`const_owner_weak_1120.rb` が境目、todo へ）。
- [x] **sp4 での計測** `[P3][M]`: 例外対応・線形コード・命令追加の版を CRuby と並べて測る。
  例外対応・線形コード・命令追加の版を、sp4 で CRuby と並べて測る。
  これまでの時間は sp3（garuby 同士）と開発機の命令数だけ。 要確認（stale?）: CRuby との sp4 の比較は bench-1（`~/ruby/src/trials/2026-11-28-garuby-vs-cruby-jit/`）で取った（先頭の user 依頼の項）。例外対応・線形コードの版の個別の比較かは未確認 確認 2026-11-29: `~/ruby/src/trials/2026-11-28-garuby-vs-cruby-jit/README.md` が「Measured by agent bench-1 on sp4」と書き、garuby と CRuby master（インタプリタ・YJIT・ZJIT）を fib / tak / loop / gcd / Optcarrot で並べている。「例外対応・線形コードの版」を個別の版として並べた測定かは未確認。

## 環境
- [x] **`fiber_deep_nest_1206` が SEGV（Fiber の中の文字列 eval の深い入れ子）** `[P2][M]`（lead 2026-12-09 の全体の関門、master ba0f2b9。通常と STRESS の両方で WHOLE_CRASH）: `Fiber.new { eval("v + v + …" 14,000 個) }.resume` などで機械スタックがあふれる（rc=139）。12-06 に `eval` が入るまでは NoMethodError で止まっていたので、`eval` で表に出た。prism の parse かコンパイラの再帰に、Fiber のスタックの残りを見る予算が要る（CRuby は SystemStackError、koruby は評価する。テストは「落ちない」だけを比べる）。Fiber のスタックとコンパイラに触るので opus（節約モードの間は待つ）。STRESS では同じ日付の `cstack_overflow_1206` も timeout（未調査）。 fiber-gc-1（2026-12-16）の観測: GC とは無関係。`v=1; p eval((["v"] * 14_000).join(" + "))` はトップレベル（main のスレッドのスタック 256 MB）では 14000 を出し、`Fiber.new { 同じ }.resume`（Fiber のスタック 16 MB、`fiber_os::STACK_BYTES`）では無言で rc=139。parse かコンパイルの再帰が Fiber のスタックを使い切る（深さの検査は `run` の入れ子にしか無い） deepnest-1（2026-12-16）で済み: 原因は compile の再帰（gdb で `Compiler::expr` / `expr_at_line` の繰り返しで SIGSEGV）。それを止めると 100,000 項で prism の AST の読み込み（`Reader::node`）、1,000,000 項で prism の C（`pm_serialize_node`）があふれた。`Compiler::expr` が `Vm::native_floor`（`run` と同じ下限）を見て SystemStackError、AST の読み込みは `prism_generic::deeper_than` が再帰無しで深さを先に数えて断る、prism の C はソース 1 byte 128 B が収まらないときその大きさのスタックのスレッドで呼ぶ（docs/frames.md 6 章）。Fiber の中の 100,000 段の入れ子の Array の `flatten` / `join` / `hash` と Hash の `hash` も SIGSEGV（actual）→ SystemStackError（expected）。テスト `fiber_deep_nest`（.expected は CRuby master）。unsafe 29 のまま。`make test`: base d47ddd5 TOTAL PASS 259219 / WCRASH 1 → 259220 / WCRASH 0（hand 258000 → 258001、FAIL +4 は fiber_deep_nest_1206 の残りの行が `Thread#value` 無しで落ちる分、cov・syntax 同じ、TIMEOUT 0 → 0）。STRESS: v4 で TOTAL PASS 254642・FAIL 627330・CRASH 0・WCRASH 0・TIMEOUT 0（03:17〜03:28 UTC、負荷 3.2）。命令数（instructions:u、1 回）: `p 1` 25,756,789 → 25,803,994、fib 10,103,911,134 → 10,103,958,416、tak 33,161,933,812 → 33,161,980,915、loop 5,725,861,010 → 5,725,909,163、gcd 7,049,645,181 → 7,049,692,046、Optcarrot −f 180 47,875,526,241 → 47,877,067,319（checksum 59662）。
- [x] **`cov_coerce300_1201` が GC stress の下でだけ終わらない（後退）** `[P1][M]`（lead 2026-12-09、全体の関門 486a901）: 通常は 0.75 秒、`GARUBY_GC_STRESS=1` では 300 秒で終わらない（RSS 42 MB で増えない）。ba0f2b9 の STRESS では timeout していないので、rat-1（Integer / Float の演算子の `coerce`、rational.rb）か hit-1（Hash の iter_lev）で入った見込み。どちらかを外した binary で切り分ける。rat-1 は coerce の helper の error 経路で stale な値を 1 つ直している（同じ種類の取り残しを疑う）。**coerce-1（2026-12-15）の結論: GC の不具合でも後退でもなく、stress の下で遅いだけ**。(1) 止まって見えたのは stdout が溜まって出ないため（`$stdout.sync = true` でも行ごとに出ない）。テストの頭 N 行を stress で流すと、510 行は 0.13 秒、515 行で 10 秒の上限に当たる。511〜515 行は `mk(self_pair)`（`coerce` が `[o, self]` を返す）で、`3 + w` が coerce を繰り返して SystemStackError まで約 10,000 段もぐる（CRuby も同じく SystemStackError、出力 417 行目〜）。(2) 段ごとに `LOG << [name, o.class]` で 2 個が生き残るので、live が約 10,000 個に増え、stress は割り当てごとにそれを全部写す（一時の trace で heap の長さ 10,127、Collector::forward が cycles の 49 %）。単独の再現（`class W; def coerce(o) = (LOG << [:x, o.class]; [o, self]); end; 3 + W.new`）: 素 0.011 秒、stress 2.76 秒（20,031 collections）、CRuby master の `GC.stress = true` は 77 秒で、割り当てごとの collection では二乗になるのは CRuby も同じ。SystemStackError の行は素の garuby で 57 行（CRuby 62）。(3) ba0f2b9 で timeout しなかったのは、そのころは 4131 行目の `1r` で「not supported yet: RationalNode」とコンパイルが止まり、1 行も走らなかったため（ba0f2b9 を組んで確かめた）。rat-1 で走るようになって表に出た。(4) 全体を stress で流した出力は素の出力と同じ（stdout の 4,032 行が一致、stress は 8 分 02 秒・RSS 41.5 MB、開発機の負荷 14 のとき。最後は素と同じ 4130 行目の Bignum の NotImplementedError）。`tools/known-hangs-stress.list` の理由の行を直した（fix-29 の「Integer#divmod/div …」は素の差の一つで、遅さの理由ではなかった）。素でも CRuby と約 1,860 行違うのは上の fix-29 の項 (1) のまま

## 2026-11-27 の整理（初回）

`[x]` の項目、または本文で「済み」と明記された項目は、`docs/todo.md` に無かった。移したものは 0 件。
コードを見て済んでいそうな項目は移さず、todo に「要確認（stale?）」と根拠を付けて残してある
（例: ユーザ定義クラスのインスタンス、ヒープオブジェクトと GC、`p` に複数引数、`Vm::exceptions`）。
ロードマップ上の済み（`A::B`、`def obj.x`、`class << x`）は `docs/current_goals.md` と
`docs/coverage.md` にあり、fde8655 / 1b807a3。

## 2026-11-29 の stale 確認で使ったスニペット

上の「確認 2026-11-29」の記号（a1・b30・c23・d4・t4 など）は、次のファイルの label。master（`~/ruby/install/master/bin/ruby`）と garuby（`target/release/garuby`）で同じファイルを走らせて出力を比べた（`t(label) { ... }` は例外も文字列にして `label: 値` を出す）。garuby の側が master と違った label は上の確認で「未済」と書いた。

### t1.rb

```ruby
def t(label)
  r = begin
    yield
  rescue Exception => e
    "EXC #{e.class}: #{e.message}"
  end
  puts "#{label}: #{r.inspect}"
end

def raiser; raise "x"; end

t("a1 backtrace_locations") { begin; raiser; rescue => e; e.backtrace_locations.class; end }
t("a2 positive?") { [1.positive?, -1.negative?, 1.5.positive?] }
t("a3 methods") { Object.new.methods.class }
t("a4 endless first") { (1..).first(3) }
t("a5 set_backtrace locs") { begin; raiser; rescue => e; l = e.backtrace_locations; e2 = RuntimeError.new("y"); e2.set_backtrace(l); [e2.backtrace.class, e2.backtrace_locations.class]; end }
t("a6 stdout=1") { $stdout = 1 }
t("a7 global_variables") { global_variables.include?(:$stdout) }
t("a8 const reinit") { $VERBOSE = nil; X1 = 1; X1 = 2; X1 }
t("a9 Numeric") { [Integer.superclass, Float.superclass, Numeric.superclass] }
t("a10 Method#parameters") { def mm(a, b = 1, *c, d:, e: 2, **f, &g); end; method(:mm).parameters }
t("a11 method_added") { class MA; def self.method_added(n); $ma = n; end; def foo; end; end; $ma }
t("a12 Symbol <=>") { [:a <=> :b, 1.__id__.class] }
t("a13 priv inst methods") { class PI; private def x; end; end; PI.private_instance_methods(false) }
t("a14 singleton of singleton") { o = Object.new; o.singleton_class.singleton_class.class }
t("a15 RUBY consts") { [RUBY_VERSION.class, RUBY_ENGINE.class, RUBY_PLATFORM.class] }
t("a16 extend") { o = Object.new; module EM; def hi; 1; end; end; o.extend(EM); o.hi }
t("a17 prepend") { module PM; def v; [:p, super]; end; end; class PC; def v; 1; end; prepend PM; end; PC.new.v }
t("a18 extended hook") { module EH; def self.extended(b); $eh = b.class; end; end; Object.new.extend(EH); $eh }
t("a19 Struct") { S1 = Struct.new(:a, :b); S1.new(1, 2).to_a }
t("a20 step noblock") { 1.step(10, 3).class }
t("a21 include chain") { module IA; end; module IB; include IA; end; class IC; include IB; end; IC.ancestors.take(3) }
t("a22 float") { [Float::INFINITY, Float::NAN.nan?, Float::MAX.class, Math.sqrt(4), 3.14159.round(2), 3.14159.floor(2), Float("1.5")] }
t("a23 rational") { 2 ** -1 }
t("a24 divmod") { 7.5.divmod(2) }
t("a25 fdiv") { 1.fdiv(2) }
t("a26 format g") { format("%g", 1.5) }
t("a27 coerce") { 1.coerce(2.5) }
t("a28 File") { [File.basename("/a/b.rb", ".rb"), File.extname("x.rb")] }
t("a29 errno") { File.read("/nonexistent") }
t("a30 Regexp") { "abc" =~ /b/ }
```

### t2.rb

```ruby
def t(label)
  r = begin
    yield
  rescue Exception => e
    "EXC #{e.class}: #{e.message}"
  end
  puts "#{label}: #{r.inspect}"
end

t("b1 alias gvar") { $a1 = 5; alias $b1 $a1; $b1 }
t("b2 $@ readonly") { begin; raise "q"; rescue; $@.class; end }
t("b3 $@ assign") { begin; raise "q"; rescue; $@ = ["x"]; $!.backtrace; end }
t("b4 raise cause") { begin; begin; raise "a"; rescue; raise "b"; end; rescue => e; e.cause.message; end }
t("b5 cause kw") { begin; raise "b", cause: RuntimeError.new("c"); rescue => e; e.cause.message; end }
t("b6 block to_ary") { o = Object.new; def o.to_ary; [1, 2]; end; r = nil; [o].each { |a, b| r = [a, b] }; r }
t("b7 $! readonly") { begin; $! = 1; rescue Exception => e; e.class; end }
t("b8 $! in rescue") { begin; raise "z"; rescue; $!.message; end }
t("b9 respond_to_missing") { o = Object.new; def o.respond_to_missing?(n, p = false); n == :foo; end; o.respond_to?(:foo) }
t("b10 NoMatchingPatternKeyError#key") { begin; {a: 1} => {b:}; rescue NoMatchingPatternKeyError => e; e.key; end }
t("b11 NMPKE new key") { NoMatchingPatternKeyError.new("x").key }
t("b12 BasicObject") { [Object.superclass, BasicObject.superclass] }
t("b13 method_missing") { class MM1; def method_missing(n, *a); [n, a]; end; end; MM1.new.zork(1) }
t("b14 priv via send op") { class V1; def +(o); 1; end; private :+; end; begin; V1.new + 1; rescue NoMethodError => e; e.message; end }
t("b15 defined $1") { "ab" =~ /(a)/; [defined?($1), defined?($&), defined?($~)] }
t("b16 defined @@x") { class DV; @@x = 1; def self.d; defined?(@@x); end; end; DV.d }
t("b17 empty **h") { def ek(*a); a; end; h = {}; ek(**h) }
t("b18 empty **h kw") { def ek2(a = 5, **k); [a, k]; end; h = {}; ek2(**h) }
t("b19 to_ary masgn") { o = Object.new; def o.to_ary; [1, 2]; end; a, b = o; [a, b] }
t("b20 cvar overtaken") { class CV1; end; class CV2 < CV1; @@z = 1; end; class CV1; @@z = 2; end; class CV2; def self.z; @@z; end; end; CV2.z }
t("b21 rescue mod $!") { x = (raise "m" rescue $!.message); x }
t("b22 visibility via Vm::send builtin") { class VB; def to_s; "s"; end; private :to_s; end; "#{VB.new}" }
t("b23 visibility builtin send") { class VB2; private def ==(o); true; end; end; [VB2.new].include?(VB2.new) }
t("b24 Proc yield") { def py; proc { yield }; end; py { 7 }.call }
t("b25 zsuper block") { class ZA; def m(x); x; end; end; class ZB < ZA; def m(x); [1].map { super }; end; end; ZB.new.m(4) }
t("b26 def in def") { class DD; def a; def b; 9; end; end; end; d = DD.new; d.a; d.b }
t("b27 undef") { class UD; def x; end; undef x; end; UD.new.respond_to?(:x) }
t("b28 private") { class PV; private; def pp1; end; end; PV.new.pp1 }
t("b29 alias_method") { class AM; def a; 1; end; alias_method :b, :a; end; AM.new.b }
t("b30 f(*a, k:1)") { def fk(*a, k: 0); [a, k]; end; fk(*[1, 2], k: 1) }
t("b31 super kw") { class SK1; def m(a, k: 0); [a, k]; end; end; class SK2 < SK1; def m(a, k: 0); super; end; end; SK2.new.m(1, k: 2) }
t("b32 yield kw") { def yk; yield 1, k: 2; end; yk { |a, k: 0| [a, k] } }
t("b33 block **{}") { def bk; yield({}); end; bk { |*a, **kw| [a, kw] } }
t("b34 block **{} 2") { def bk2(**h); yield(**h); end; bk2 { |*a| a } }
t("b35 destruct") { [[1, [2, 3]]].map { |a, (b, c)| [a, b, c] } }
t("b36 fwd") { def fw(...); fk(...); end; fw(1, k: 3) }
t("b37 anon splat") { def an(*, **); fk(*, **); end; an(1, k: 4) }
t("b38 gvar op=") { $g7 = 1; $g7 += 1; $g7 }
t("b39 __dir__") { __dir__.class }
t("b40 case in") { case [1, 2]; in [a, b] then a + b; end }
t("b41 redo/while break v") { i = 0; x = while true; i += 1; break i if i > 2; end; x }
t("b42 when *list") { l = [1, 2]; case 2; when *l then :hit; end }
t("b43 masgn") { a, b = 1, 2; a, b = b, a; x, *y = 1, 2, 3; *z, w = 1, 2, 3; [a, b, x, y, z, w] }
t("b44 interp") { "a#{1 + 1}b" }
t("b45 block spread opt") { [[1, 2]].map { |a, b = 3| [a, b] } }
t("b46 block splat") { [[1, 2]].map { |*a| a } }
t("b47 p multiple") { p 1, 2 }
t("b48 user instance") { class UP; attr_accessor :a; def initialize(a); @a = a; end; end; UP.new(3).a }
t("b49 hash fetch") { {a: 1}.fetch(:a) }
t("b50 raise msg") { begin; raise "boom"; rescue => e; [e.message, e.backtrace.class]; end }
t("b51 Hash default_proc=") { h = {}; h.default_proc = proc { |hh, k| k }; h[3] }
t("b52 Hash to_proc") { {a: 1}.to_proc.call(:a) }
t("b53 curry") { proc { |a, b| a + b }.curry[1][2] }
t("b54 >> <<") { f = proc { |x| x + 1 } >> proc { |x| x * 2 }; f.call(1) }
t("b55 Proc#parameters") { proc { |a, b| }.parameters }
t("b56 Proc#==") { pr = proc {}; pr == pr.dup }
t("b57 define_method") { class DM; define_method(:q) { 5 }; end; DM.new.q }
t("b58 instance_exec") { 3.instance_exec(2) { |x| self + x } }
t("b59 method obj") { 1.method(:+).call(2) }
t("b60 singleton") { o = Object.new; def o.sx; 1; end; [o.singleton_methods, o.singleton_class.class] }
t("b61 const_get") { Object.const_get(:String) }
t("b62 const_set") { Object.const_set(:CS1, 5); CS1 }
t("b63 A::B ||=") { module AB1; end; AB1::Q ||= 3; AB1::Q }
t("b64 Const target masgn") { module AB2; end; AB2::A, AB2::B = 1, 2; AB2::B }
t("b65 Class.new name") { XC = Class.new; XC.name }
t("b66 Module.nesting") { Module.nesting }
t("b67 private_constant") { class PCn; Z = 1; private_constant :Z; end; PCn::Z }
t("b68 const_missing") { class CMi; def self.const_missing(n); n; end; end; CMi::Foo }
t("b69 const_defined") { Object.const_defined?(:String) }
t("b70 constants") { module CM1; A = 1; end; CM1.constants }
```

### t3.rb

```ruby
def t(label)
  r = begin
    yield
  rescue Exception => e
    "EXC #{e.class}: #{e.message}"
  end
  puts "#{label}: #{r.inspect}"
end

t("c1 range max endless") { (1..).max }
t("c2 range min endless") { (1..).min }
t("c3 min(n)") { [5, 3, 9, 1].min(2) }
t("c4 range max(n)") { (1..10).max(2) }
t("c5 beginless max2") { (..5).max(2) }
t("c6 Float::INFINITY") { Float::INFINITY }
t("c7 Math") { Math.sqrt(4) }
t("c8 Float()") { Float("1.5") }
t("c9 floor(n)") { 3.14159.floor(2) }
t("c10 round(n)") { 3.14159.round(2) }
t("c11 singleton name") { Object.new.singleton_class.inspect.gsub(/0x\h+/, "0xX") }
t("c12 bignum") { 2**100 }
t("c13 dyn symbol") { "a#{1}".to_sym }
t("c14 big float") { 1.5e300 }
t("c15 private <=> sort") { class VC; include Comparable; attr_reader :v; def initialize(v); @v = v; end; def <=>(o); v <=> o.v; end; private :<=>; end; [VC.new(2), VC.new(1)].sort.map(&:v) }
t("c16 public_method_defined?") { String.public_method_defined?(:upcase) }
t("c17 NoMethodError#name") { begin; 1.zork; rescue NoMethodError => e; e.name; end }
t("c18 instance_method") { String.instance_method(:upcase).class }
t("c19 class_eval blk") { String.class_eval { 1 } }
t("c20 backtrace reraise") do
  def r1; raise "a"; end
  def r2; r1; end
  begin
    begin; r2; rescue => e; $saved = e; end
    def r3; raise $saved; end
    r3
  rescue => e2
    e2.backtrace.map { |l| l.sub(/^.*:(\d+)/, 'F:\1') }
  end
end
t("c21 SystemStackError") do
  def deep(n); deep(n + 1); end
  begin; deep(0); rescue SystemStackError => e; e.class; end
end
t("c22 alias gvar $;") { alias $semi $;; $semi }
t("c23 const reinit warn") { $VERBOSE = false; CR1 = 1; CR1 = 2; CR1 }
t("c24 hash default") { Hash.new { |h, k| k * 2 }[4] }
t("c25 Hash.new proc fetch") { h = {a: 1}; h.fetch(:b, 9) }
t("c26 Struct features") { S2 = Struct.new(:a); s = S2.new(1); [s.to_h, s == S2.new(1), s.dup.a, s.hash == S2.new(1).hash] }
t("c27 pack") { [1, 2].pack("C*") }
t("c28 pack other") { [1].pack("N") }
t("c29 Integer#[]") { [5[0], 5[0, 2], 5[0..1]] }
t("c30 fill blk") { [1, 2, 3].fill { |i| i * 2 } }
t("c31 tr") { "hello".tr("el", "ip") }
t("c32 1 + :a") { 1 + :a }
t("c33 \\0 inspect") { "a\0b".inspect }
t("c34 circular include") { module CI1; end; module CI2; include CI1; end; CI1.include(CI2) }
t("c35 opt_and") { [5 & 3, 5 | 3, 1 << 3] }
t("c36 warn category") { warn "w", category: :deprecated; 1 }
t("c37 print $\\") { $\ = nil; 1 }
t("c38 StringIO") { require "stringio"; StringIO.new("a").read }
t("c39 private_method_defined?") { String.private_method_defined?(:puts) }
t("c40 const_source_location") { Object.const_source_location(:String) }
t("c41 ancestors prepend") { class PA1; end; module PA2; end; PA1.prepend(PA2); PA1.ancestors.take(2) }
t("c42 Module.new blk") { Module.new { def zz; 1; end }.instance_methods }
t("c43 Class.new inherited") { class CIh; def self.inherited(k); $inh = true; end; end; Class.new(CIh); $inh }
t("c44 instance_eval string") { 1.instance_eval("self + 1") }
t("c45 eval string") { eval("1 + 1") }
t("c46 Proc break") { pr = proc { break 1 }; begin; pr.call; rescue LocalJumpError => e; e.class; end }
t("c47 Comparable Numeric") { Numeric.include?(Comparable) }
t("c48 wrong args") { {}.default(1, 2) }
t("c49 Data") { Data.define(:a).new(a: 1).a }
t("c50 Set") { require "set"; Set.new([1]).size }
```

### t4.rb

```ruby
def r1; raise "a"; end
def r2; r1; end
begin
  begin; r2; rescue => e; $saved = e; end
  def r3; raise $saved; end
  r3
rescue => e2
  puts e2.backtrace
  puts e2.backtrace.size
end
o = Object.new
puts o.singleton_class.inspect.size > 0
puts o.singleton_class.inspect.size > 0
def deep(n); deep(n + 1); end
begin; deep(0); rescue SystemStackError => e; puts e.class, e.message; end
$VERBOSE = false
CR1 = 1
CR1 = 2
```

### t5.rb

```ruby
o = Object.new
puts o.singleton_class.inspect
puts [3,1].max(2).inspect
```

### t6.rb

```ruby
class X; def ==(o); raise "q"; end; end
begin; X.new != 1; rescue => e; puts e.backtrace; end
```

### t7.rb

```ruby
def t(label)
  r = begin
    yield
  rescue Exception => e
    "EXC #{e.class}: #{e.message}"
  end
  puts "#{label}: #{r.inspect}"
end

t("d1 print $\\") { $VERBOSE = nil; $\ = "X\n"; print "a"; $\ = nil; 1 }
t("d2 $/ = 3") { $/ = 3 }
t("d3 English") { require "English"; $ERROR_INFO.inspect }
t("d4 MonitorMixin extend") { require "monitor"; o = Object.new; o.extend(MonitorMixin); o.mon_synchronize { 5 } }
t("d5 BasicObject mm") { BasicObject.private_instance_methods(false).include?(:method_missing) }
t("d5b Kernel mm") { Kernel.private_instance_methods(false).include?(:method_missing) }
t("d6 defined private") { class DP; private def m; end; end; defined?(DP.new.m) }
t("d7 redo") { n = 0; r = []; [1].each { |x| n += 1; r << n; redo if n < 3 }; r }
t("d8 detailed_message") { RuntimeError.new("x").detailed_message }
t("d9 Class#<") { Integer < Numeric }
t("d10 depth") do
  $d = 0
  def dd; $d += 1; dd; end
  begin; dd; rescue SystemStackError; end
  $d > 9000 && $d < 20000
end
t("d11 3-arg raise") { begin; raise RuntimeError, "m", ["a:1"]; rescue => e; e.backtrace; end }
t("d12 dyn sym") { "foo#{1}".to_sym.inspect }
t("d13 Module#name anon") { Module.new.name }
t("d14 module_function") { module MF; module_function; def mf; 1; end; end; MF.mf }
t("d15 for splat") { r = nil; for *a in [[1, 2]]; r = a; end; r }
t("d16 inherited") { class IH; def self.inherited(k); $ih = k.superclass; end; end; Class.new(IH); $ih }
t("d17 cvar in block") { class CB; @@a = 1; def self.g; [1].map { @@a }; end; end; CB.g }
t("d18 __alias_global") { send(:__alias_global, 1, 2) }
t("d19 Warning.warn") { Warning.respond_to?(:warn) }
t("d20 Hash#default") { Hash.new(5).default }
```

### t8.rb

```ruby
def dd(n); $d = n; dd(n+1); end
begin; dd(0); rescue SystemStackError; end
puts $d
```

### t9.rb

```ruby
p 1.instance_eval { self + 1 }
p String.instance_method(:upcase).class
puts [1,2].sum
```

- [x] `[P2][S]` fix-9（2026-12-09、sonnet）: `String#succ` / `next` / `succ!` / `next!`（ASCII）、String の Range（`each` / `to_a` / `min(n)` / `max(n)` / `first` / `count` / `sum` / `reverse_each`）、`String#scan`（String / Regexp、ブロックあり・なし、`$~`）、`Proc#>>` / `<<` / `curry` と Method の同名（`procext.rb` を最初の呼び出しで読む）、`Kernel#frozen?`（frozen の状態が無いので、即値・Float・Range だけ true、ほかは false）。テスト `fix9_succ_scan_compose`。起動 +9K 命令（16,797K → 16,806K）。
- [x] （fix-13、2026-12-10）struct-1 の残りの `S.new(5 => 1)` の IndexError は master と同じと確認（`ArgumentError: unknown keywords: 5`、IndexError は `[]=`）、`Struct.new("Foo")` の 2 回目は master と同じ警告（`redefining constant Struct::Foo`、呼び出し側の位置）で定数を差し替える。misc-1 の残りの `SystemCallError.new(errno)` / `new(msg, errno [, func])` は Errno のクラスを返す（builtins.rs の Rust の singleton `new`。errno 1〜39 の名前表からクラスを必要なときに作る。表に無い番号は errno 付きの `SystemCallError`、strerror は std の文面で表は不要）。起動 16.336M → 16.216M 命令（prelude の Errno 行を Rust に移して -120K）。rubyharness の struct / errno / data は PASS 変化なし（266 / 5 / 88、他の欠け〔String#sub、File〕が先に止める）。

- [x] （user 依頼 2026-12-09「optcarrot で CRuby に勝ちたい」の下）run-1（2026-12-10、`~/ruby/src/trials/2026-12-10-garuby-run-dispatch/`、開発機の命令数、3 回の最小）: 45acb91 案 3（`run_body` の match を網羅にして tag の範囲検査を消した。jump 表の基点が毎回 `lea` になり差し引き 1 命令 / op）、0b6bf79 案 1 の小さい段（フレームのレジスタを `&mut [Value]` で局所に持ち、`reload!` と `slow_op` の後に取り直す。unsafe なし）、04d040d call-1 の残りの 1 つ（速い呼び出しかどうかとフレームの大きさを cache を埋めるときに決める。1 呼び出し 308 → 291）。6070436 から: fib −6.0 %、tak −4.9 %、gcd −8.8 %、loop −10.5 %、空の while −10.3 %、Optcarrot `-f 180` 79.53G → 76.43G（−3.9 %、424.6M / フレーム）。sp4 の時間は未測定
- [x] （user 依頼 2026-12-09「optcarrot で CRuby に勝ちたい」の下）call-2（2026-12-10、`~/ruby/src/trials/2026-12-10-garuby-call2/`、開発機の命令数、3 回の最小）: Optcarrot の send の落ち先を数えて（`data/counts-base.txt`）大きい順に。92d9114（`opt_aref` の受け手が Fixnum・添字が Fixnum で Integer#[] が再定義されていなければ `opt_send` でビットを返す。6.9M 回）、f28a9dc（`call_site` で builtin の `send` / `__send__` に Symbol が来たら、引数を 1 つ詰めて名前のメソッドを素の呼び出しとして呼ぶ。CRuby の vm_call_opt_send と同じく `send` のフレームは無い。3.6M 回、それまでは Ruby のメソッドを入れ子の `run` で走らせていた）、dae9bbe（`send_slow` で素の attr_reader / attr_writer を `call_site` を通さず。2.1M 回）。Optcarrot `-f 180` 70,562M → 69,481M → 68,810M → 68,739M（計 −2.58 %、381.9M / フレーム）、fib・tak・gcd・loop・空の while・call0/1・ivar は ±0.00 %。sp4 の時間は未測定
- [x] （user 依頼 2026-12-09「optcarrot で CRuby に勝ちたい」の下）`[P1][S]` （user 2026-12-10「opt_aref みたいなのにしないの？」）Integer#[] はいま `opt_aref` の `run` の外（`opt_send`）で処理している（call-2）。`run` の中の速い経路に Integer（Fixnum の受け手と添字）を足した版を試し、while / fib / loop が変わらず Optcarrot が減れば入れる。`Integer#>>`（YARV に opt 命令なし、Optcarrot 0.6M 回）も同じ形で見る。call-3 の次の中核の作業。user 2026-12-10「opt_send を拡張するのだと、opt_send が無茶苦茶でかくなっちゃうんじゃないの」: `opt_send`（いま 5.6 KB、18 種の opt 命令の外れ先を 1 つで受ける）には型ごとの場合をもう足さない。命令ごとの小さい `#[inline(never)]` の外れ先（`opt_aref_slow` など）に分け、call-2 の Integer#[] もそこへ移す。分けた前後で Optcarrot と fib / while の命令数を比べる → opt-4（2026-12-10、`~/ruby/src/trials/2026-12-10-garuby-opt4/`、開発機の命令数、3 回の最小）: `opt_send` は素の send だけ（5554 → 2271 バイト）。型ごとの場合は命令ごとの `opt_ltlt` / `opt_aset` / `opt_not` / `opt_block_given` へ。`slow_op` は `Send` だけを見て残りは小さい `opt_op` へ（`slow_op` の `match` に腕を足すと jump table になり call0 +4 / 呼び出し。`OptLtlt` を `slow_op` で見るだけで +3 / 呼び出し: call-3 の説明の付かなかった +3 はこれ）。Integer#[] は `run` の `opt_aref` の速い経路に入れた（while / loop / fib / 空の while ±0）。`>>` は新しい `opt_gtgt`（YARV に無い。`run` に Fixnum の速い経路）、Fixnum の `<<` は `opt_ltlt` の外れ先に（`run` に置くと Array の push が +12 命令）。base 428459a から: fib −0.78 %、tak −0.73 %、call0 −3 / 呼び出し、loop・空の while ±0、ltlt +1.39 %（`opt_op` を経る分）、Optcarrot `-f 180` 65.93G → 64.68G（−1.90 %、359.3M / フレーム）
- [x] （user 依頼 2026-12-09「optcarrot で CRuby に勝ちたい」の下）call-3（2026-12-10、`~/ruby/src/trials/2026-12-10-garuby-call3/`、開発機の命令数、3 回の最小）: 57fdf98（`send_op` で 8 / 16 レジスタ以下のフレームは固定の store で nil を埋め、引数を境界検査 1 回で copy。`Code::frame` = nregs + nenv を `reload!` に。`leave` は呼び手のレジスタを書いてから frame を外す）、d142664（`opt_ltlt` の Array への push を `slow_op` から直に。`other_op` の prologue と dispatch を通らない、push 1 回 −111 命令）。1 呼び出し call0 291 → 274、fib −7.2 %、tak −3.5 %、Optcarrot `-f 180` 68,739M → 65,934M（−4.08 %、366.3M / フレーム）。while・loop・空の while ±0。sp4 の時間は未測定
- [x] （user 依頼 2026-12-09「optcarrot で CRuby に勝ちたい」の下）comp-2（2026-12-10、`~/ruby/src/trials/2026-12-10-garuby-comp2/`、開発機の命令数、3 回の最小）: 案 8・5。cdae145（`opt_lt`〜`opt_neq` と `_imm` の直後がその値の `branch` なら `opt_*_branch`: 速い経路が分岐まで行う。遅い経路は元の op の send で、そのあと残した `branch` が走る）、beaa124（`get_instance_variable_branch`、同じ形）。Optcarrot `-f 180` 71,755M → 70,562M（−1.66 %、392.0M / フレーム）、while 1,179.8M → 1,079.8M（−8.5 %）、loop −4.7 %、fib −2.5 %、tak −2.6 %、gcd −4.4 %、call −2.4 %、ivar −4.2 %
- [x] （user 依頼 2026-12-09「optcarrot で CRuby に勝ちたい」の下）comp-1（2026-12-10、`~/ruby/src/trials/2026-12-10-garuby-compiler-ops/`、開発機の命令数、3 回の最小）: 案 6・2 と案 4。c203453（lower: 読まれない block 引数へのコピーを出さない〔使わない `if` の値〕、命令の無い block を通り抜ける〔その `return` / `jump` の先へ、同じレジスタを調べた `branch` は行き先を決め、ほかは `branch` を写す。`a && b` を値にしてもう一度調べない〕、jump の先の jump / return をたどる、届かない命令と直後への jump を消して pc を詰める）、d1dad1e（`opt_plus` / `minus` / `lt` / `le` / `gt` / `ge` / `eq` / `neq` / `and` / `or` の右辺が i32 の Integer の `lit` なら `opt_*_imm`。遅い経路は同じ Integer を作業用レジスタに置いて同じメソッドを send）。dac04ff から: fib −15.1 %、tak −9.2 %、gcd −13.1 %、loop −22.6 %、空の while −28.9 %、call0 −10.5 %、ivar −18.7 %、Optcarrot `-f 180` 76.41G → 71.76G（−6.1 %、398.6M / フレーム）。sp4 の時間は未測定
- [x] （user 依頼 2026-12-09「optcarrot で CRuby に勝ちたい」の下）opt-5（2026-12-10、`~/ruby/src/trials/2026-12-10-garuby-opt5/`、開発機の命令数、3 回の最小）: Optcarrot の perf と op ごとの数え（`data/counts-base.txt`）で順位付け。1dfc655（`branch` への `jump` をその `branch` にする: Optcarrot 64.678G → 64.538G、−0.22 %、他 ±0.00 %）、35fae27（`opt_mod_imm`: → 62.880G、−2.57 %。while −4.90 %・fib −1.31 % など全ベンチ減、原因は `run_body` の機械語で未特定）。1 フレーム 359.3M → 349.3M。関門の残りは todo

## fix-24（2026-12-11）
- [x] `END { }`（`at_exit` へ下ろす、site ごとに 1 回）、`a[*x] ||= v` / `a[*x] += v` / `a[*[1]], a[*[2]] = 1, 2`（splat 付きの `[]` / `[]=` の send）、`Dir.chdir`（ブロック付き）/ `Dir.pwd` / `Dir.getwd`。rubyharness hand の PASS 142237 → 149162。起動 26.44M 命令。

## fix-35（2026-12-11）
- [x] rubyharness の全 .rb（t/hand・syntax・cov・cruby_cov、3474 本）で Rust の panic で止まるのは 9 本 → 0 本。サイト別: float.rs の sprintf で 65535 を超える精度（`format!` の幅・精度が u16）、`sleep(NaN)`（Duration）、`Random.allocate.dup` / `.seed`（@__rng 無し）、`->(a = a)` / 後ろの任意引数を読む既定値（未設定の印が漏れる。compile.rs で既定値を評価する前に nil を入れる）、`String.dup.new` / `Float.dup.new`（dup したクラスの body。`@__alloc_like` に元のクラスを持つ）、`Hash` の `eql?` が検索中に Hash を変える（hash.rs の hash_find が探し直す）。テスト `tests/rb/panic_sites_fix35.rb`。起動 26.376M → 26.356M 命令、Optcarrot 47.2556G → 47.2591G（+0.007 
## fix-35（2026-12-11）
- [x] rubyharness の全 .rb（t/hand・syntax・cov・cruby_cov、3474 本）で Rust の panic で止まるのは 9 本 → 0 本。サイト別: float.rs の sprintf で 65535 を超える精度（`format!` の幅・精度が u16）、`sleep(NaN)`（Duration）、`Random.allocate.dup` / `.seed`（@__rng 無し）、`->(a = a)` / 後ろの任意引数を読む既定値（未設定の印が漏れる。compile.rs で既定値を評価する前に nil を入れる）、`String.dup.new` / `Float.dup.new`（dup したクラスの body。`@__alloc_like` に元のクラスを持つ）、`Hash` の `eql?` が検索中に Hash を変える（hash.rs の hash_find が探し直す）。テスト `tests/rb/panic_sites_fix35.rb`。起動 26.376M → 26.356M 命令、Optcarrot 47.2556G → 47.2591G（+0.007 %）。

## freeze-2（2026-12-16、freeze-1 の残り）
- [x] fix-9 の (1) `Kernel#frozen?` は仮: freeze-1（6dd67c7）で本物の凍結の状態を入れて済み。
- [x] fix-9 の (4) / freeze-1 の ENV: `ENV.keys` / `values` / `[]` / `fetch` / `to_a` / `assoc` などが frozen の String を返す（`ENV.keys.all?(&:frozen?)` actual false、expected true。値は env.rs で凍結、env.rb は読むたび `dup.freeze`、CRuby と同じく毎回別のオブジェクト）。
- [x] freeze-1 (1): `FrozenError.new(msg, receiver: x)`（actual ArgumentError、expected `#receiver` が x。`receiver:` なしは ArgumentError "no receiver is available"、未知のキーワードは ArgumentError）。
- [x] freeze-1 (2): 凍結したオブジェクトの特異クラスへの定義（`def o.x` / `define_singleton_method` / `singleton_class.define_method`）は FrozenError（actual 通る、expected FrozenError）。`freeze` が特異クラスも凍結し、凍結済みのオブジェクトの特異クラスは凍結で作る。
- [x] freeze-1 (4): `nil.to_s`・`true.to_s` / `inspect`・`false.to_s` / `inspect`・`Symbol#to_s` は凍結（master: `nil.to_s.frozen?` true、`nil.inspect` は false）。`StringIO.new(凍結した String)` は書き込みを IOError "not opened for writing"、"w" などの mode は Errno::EACCES、`string=` も凍結を見る。
- [x] freeze-1 (6): すでに compare_by_identity の凍結した Hash の `compare_by_identity` は self（凍結で identity でないものは FrozenError のまま）。
- [x] 新しく timeout する 3 本（2026-12-06 全体の関門、master ea9728f）: `cov_itmut342_1201`・`fix24_clamp_set_1201` は hit-1 で直した。3 本目の `endless_limits_1122` は 2026-12-16 に timeout しない（STRESS でも FAIL の出力差だけ、差は todo に移した）。`cov_lazy59_1129`・`cov_lz278_1130` は単独では通る（負荷による遅さ）。
- [x] （heap2-api 2026-12-22、docs/heap2.md の H0a と 6.2）heap への直接アクセスを包む API を今の heap（`Vec<Object>`）の上に作った: `impl Heap` の accessor（`class` / `set_class` / `shape` / `set_shape` / `identity` / `kind` / `is_a` / `slots` / `slots_mut` / `push_slot` / `remove_slot` / `copy_slots` / `array` / `array_mut` / `with_array` / `string` / `string_mut` / `with_string` / `env_parent` / `env_vars` / `float` / `range` / `fiber` / `proc` / `method` / `binding` / `external::<T>`）、`ArrayBuf` / `StrBuf`（`heap::Buf<T>`、中身は private な `Vec`、unsafe なし）、型つき constructor（`Vm::new_object` / `new_string_of` / `new_array_of` / `new_float_object` / `new_range` / `new_env` / `new_proc` / `new_method` / `new_binding` / `new_fiber` / `new_external` / `new_exception`）。`Vm::array` は `Option<&[Value]>`。vm.rs の helper（ivar・frozen・singleton class・例外・`with_array` / `with_string` など）と shape.rs・sclass_gc.rs・stdio.rs・env.rs は accessor に載せ、builtin 側の単純な `vm.alloc(Object::new(..))` 32 か所は constructor に置き換えた。builtin 側の `Body::` の match は H0b（todo）。
- [x] （heap2-api 2026-12-22、「H1b の前に要る準備」の (1) と (3) の一部）shape.rs の assert を「shape の id は `SHAPE_EXT`（bit 30）未満」にした（`shape::SHAPE_EXT`）。`Class::slots_hint`（instance の slot 数の最大）を足し、cache を外れた ivar の代入（`Vm::set_ivar_unchecked`）が `Vm::note_slots` で記録する。読む所は H1b（todo に残した）。
- [x] （heap2-builtins 2026-12-22、docs/heap2.md 6.2「H0b as built」）H0b: builtin 側のファイル（builtins.rs・array.rs・hash.rs・regexp_stub.rs・method.rs・binding.rs・proc.rs・float.rs・bignum.rs・fiber.rs・random.rs・shape.rs のテスト）の `Body::` の match と `heap.get` / `get_mut` を 6.2 の対応表どおり accessor と型つき constructor に置き換えた（どのファイルも 0、残りは heap.rs と vm.rs の H1b の 27 行）。`dup_with` は `Heap::kind` で kind の constructor を呼んでから `copy_slots`、`alloc_body` は `alloc_kind` + `new_of_kind`。`Vm::array_mut` を消し、`Vm::heap_body`・`Heap::array_buf` は private。命令数はベンチごとに H0a から ±0.3 % 以内（binary_trees +0.276 %、alloc_small +0.174 %、ほかは +0.003 % 以下）。
