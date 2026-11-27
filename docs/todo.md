# TODO

- **user 依頼（2026-11-28）** `[P1][M]`: 「CRuby (yjit, zjit) との比較を入れておいてね。」「ベンチマークは sp4 でやってね（sp3 でもいいけど）」— fib / tak / loop / gcd と Optcarrot を garuby・CRuby master（インタプリタ・YJIT・ZJIT）で sp4 で、ベンチごとに。**済み**（bench-1、`~/ruby/src/trials/2026-11-28-garuby-vs-cruby-jit/`、artifact https://claude.ai/artifact/3ge35JXhQykJ9sMQfNiuy2）。Optcarrot `-f 180` の fps 中央値: garuby 14.2、CRuby 59.5、YJIT 305、ZJIT 322（n = 5）
  - [ ] **fib / tak が 11-26 の版より遅い**（bench-1 が見つけた）: sp4 の時間で fib 0.652 → 1.245 s、tak 2.014 → 3.820 s（b2bf1f5 の binary と 32b976b の binary、同じ日に同じ機械で）、gcd は 1.166 → 0.754 s と速くなった。lead が開発機で命令数を確かめた: fib 13.69G → 19.32G（+41 %）。~~merge ごとの命令数は前の merge とだけ比べていたので、積み重なった分を見落とした~~（lead の推測、perf-1 で**撤回**: 増えたのは agent の手順の前、2026-11-26〜27 の直接の commit で、1 呼び出し 437 → 705.5 命令の頂点は 1b807a3。agent の merge はどれも ±0 か減らした）。perf-1（`~/ruby/src/trials/2026-11-28-garuby-call-path-regression/`）の結論:
    - 命令数の主な段: 69f1b1b ブロック（+78 / 呼び出し）、c879b0d heap と GC（+50、`class_of` が関数呼び出しに・`Heap::get`）、c28a06e 呼ばれる側のレジスタを毎回 nil で埋める（+37、外す実験で 51 減る）、6c1d403（`class_of` 20）、`check_arity` が関数呼び出し（22）。LTO の効果は小さい（master で 0〜2 %）
    - **時間が延びた原因は別**: 658ca62（`slow_op` を外に出した）は命令数 −7.5 % だが cycles は fib +10 %・gcd +20 %。`slow_op(op: Op, …)` が op を値で受け、毎回スタックに書いて読み直す（store-to-load forward が 1 呼び出し 21.7 → 42.0）。命令数だけ見る検査ではこれが改善に見えた
    - [ ] **perf-2: `slow_op` が `code.ops[pc - 1]` を読み直す**（patch は trials の `patches/slow-op-reads-op.patch`、2 行）。開発機の cycles の中央値: fib −13 %・tak −17 %・gcd −34 %・loop −38 %（命令数は −0.7〜3.5 %）。`make test` / STRESS は未。sp4 で測り直す。nil-1（`run` に触る）の後
    - [ ] 次の候補（perf-1 の順位）: nil で埋めるのを最初の GC 点より前に読みうるレジスタだけにする（51 / 呼び出し、docs/gc.md の理屈を先に確かめる）、呼び出しの経路の struct の丸ごとの copy（フレームの 48 バイト、cache の 40 バイト）と Send の後の `reload!`、レジスタの読み書きのたびの配列の長さの検査（約 40 / 呼び出し）、dispatch の既定の腕（2 / op）
    - [x] 関門に cycles か store-to-load forward（`ls_stlf`）を足すか → 足さない。ときどき sp4 で測る（user 2026-11-28「まぁ、時々 sp4 などでちゃんと計ってってやればいいよ。そんなに毎回厳密にはからないでも。時間かかるしね。」、CLAUDE.md「計測機と排他」）
  - [ ] bench-1 の残り: garuby に `ENV` が無く ruby-bench の harness が動かない、`loop` ベンチはトップレベルのループで JIT が何もコンパイルしない（JIT と比べるならメソッドの形が要る）、sp4 の CRuby master は 2026-11-25 のまま、YJIT の fps が harness（285–287）と `--benchmark`（299–305）で違う理由は未確認
- **user 依頼（2026-11-28）** `[P1][S]`: 「BASSAN 命令リファレンスは最新？　命令の順番がバラバラなので、カテゴリごとにまとめてほしい。」— lead の確認: 最新でない。`enum Insn` のうち 17 命令（`new_array` / `splat_array` / `concat_array` / `new_hash` / `new_range` / `new_env` / `outer_env` / `block_proc` / `new_lambda` / `new_string` / `concat_strings` / `to_s` / `get_instance_variable` / `set_instance_variable` / `singleton_class` / `get_constant_from` / `set_constant_in`）に表の行が無い。**済み**（doc-1、merge 2d3f149）: 60 命令すべてに行、8 つの種類ごとの表、古い記述（`get_local` の書式、5b 章の環境、8・9 章）を直した。マージのたびに `ruby tools/check_bassan_doc.rb` で抜けを見る
- **user 依頼（2026-11-28）** `[P1][M]`: 「nil_p 命令っているの？　nil ならジャンプ、みたいな命令のほうがよくない？」— lead の調べ: `nil_p` を出すのは `a&.b`（compile.rs `safe_navigation`）と pattern の `deconstruct` の cache の 2 か所だけで、どちらも直後が `branch`。線形コードでは `NilP` は `slow_op` にあり、`a&.b` 1 回で `slow_op` を 1 回通る。YARV は `branchnil`。lead は「A: SSA は `nil_p` + `branch` のまま、線形コードで `branch_nil` にまとめる（JISSAN を Ruby から離しておくため）/ B: bassan の terminator に `branch_nil` を足して `nil_p` を消す」を出し、user「ん－、Ruby 特化でいいや。別言語作る余裕無さそうだから。」→ **B**（JISSAN は Ruby 特化でよい、design.md 2）。コンパイラと `run` に触るので core-10 の後。`branch_nil` は `run` に置く単純な命令、命令数を測る、bassan.html と `tools/check_bassan_doc.rb` を通す。**済み**（nil-1、merge fa937dd）: bassan の `Term::BranchNil`、`nil_p` は消した。agent の報告: nil の `a&.b` 1 回で −81 命令、fib / tak −0.15 %。lead の m22（rubyharness da30995）: PASS 5134 / STRESS 5128 / no-opt 5134、WCRASH 1・STRESS の timeout 1（`fiber_pool_reuse`）はもとから
  - [x] core-10（merge 983875e）: 取り込みの推移（include / prepend / extend がモジュールの取り込んだものも、CRuby の順で。循環は ArgumentError、モジュールへの取り込みは既に取り込んでいるクラスにも届く）、同じモジュールが ancestors に 2 回あるときの `super`（フレームの flags の上位ビットに「何番目の出現か」、`op_super` は cold。`super_duplicate_module` の STRESS の timeout が消えた）、`method_added` / `singleton_method_added`（そのメソッドを定義するまで hook を探さない）、特異クラスの特異クラス、特別なグローバル変数の型検査と `global_variables`、`already initialized constant` の警告（`$VERBOSE` / `$DEBUG` は false で始まる）、`instance_methods` の仲間・`__id__`・`Symbol#<=>`・`Module#const_set`、splat が例外を出せる（`can_raise`）と終わりの無い Range の RangeError。builtin を足した: `global_variables`、`method_added` / `singleton_method_added`（何もしない）、`instance_methods` / `public_` / `private_` / `protected_instance_methods`、`__id__`、`Symbol#<=>`、`const_set`。agent の報告（rubyharness 846785f）: `make test` PASS 4802 → 5133、STRESS 4796 → 5127、no-opt 4802 → 5133、why.rb の ok 302 → 325、命令数 fib −0.15 %・tak +0.16 %・gcd / while ±0
  - [ ] core-10 の残り: `$stdout` / `$stderr` の「must have write method」（IO が無い。`respond_to_missing?` も見る）、`Exception#backtrace_locations`（8 ファイル）、特異クラスの中の定数の警告の名前、モジュールを `class A` で開いたときの TypeError に「previous definition」が付かない、`instance_methods` の順が intern 順、終わりの無い Range の `first(n)`、`"a".."c"` の splat は TypeError のまま、clone した object が特異クラスを共有すると `singleton_method_added` の受け手を間違えうる、`Integer#positive?`・`Module#methods`（85 の fileutils）、`cargo test --release` で heap のテストが落ちる（debug だけで通る、master でも）。lead がマージで気づいたもの: `$x = v` が毎回 `set_global_checked` を通り、変数名の `String` を作って照合する（グローバル変数を多く書く負荷で遅い、未計測）。`SUPER_SKIP_SHIFT` = 8 はフレームの flags（いまは 16 まで）と重ならないことを compile 時に検査していない。`Heap::find_of_class` はヒープの全走査（`singleton_method_added` のときだけ）
  - [x] doc-1 が見つけた不具合（core-10 で済み）: `Insn::can_raise` が `SplatArray` を出ないとしているが、VM は Integer でない Range で `TypeError` を出す。`begin; [*("a"..)]; rescue TypeError; end` が捕まえられずに落ちる。ほかに `can_raise` が真で VM は出さないもの（`intern`・`new_env`・`new_lambda`・`define_method`）は try の辺が余分なだけ。`get_constant` / `get_constant_from` が `const_missing` を呼ぶか未確認

- **user 依頼（2026-11-27）** `[P1][L]`: 「builtin を増やさない方針の見直し 以外を全部やって」— lead の候補 3 つのうち、control frame stack と JIT なしで Optcarrot の 2 つ。`docs/current_goals.md` に順序と builtin の扱い（lead の解釈）を書いた
  - [x] Optcarrot で何が止まるかの調べ（コードに触らない）: `docs/optcarrot.md`（oc-1、2026-11-27）。止まった理由 20 個（中核 2・builtin 14・Float 1・Regexp 2・IO 1）。Ruby の shim と避け方を入れた 1 ファイルで、garuby は `-f 180` を CRuby と同じ checksum 59662 で完走した
  - [x] control frame stack（cfs、merge 72135bb。段 1〜5: フレームの列、Ruby から Ruby への send / super / yield で Rust が再帰しない、`unwind`、builtin のフレームと raise の時点の backtrace、`MAX_FRAMES` = 10,000 とネイティブスタックの検査、スレッドのスタック 1 GB → 256 MB。命令数 fib −3.7 %・while −6.5 %・tak −3.0 %・gcd −2.7 %（agent の計測）。残り: クラス本体・`binary`・`ToS`・`checkmatch`・`method_missing`・`call_proc` はまだ入れ子の `run`、Rust だけの再帰（`flatten`、入れ子の Array の `inspect`）に深さの検査が無い、`default_visibility` / `missing_reason` を Fiber ごとにするかは Fiber の段で、prelude のメソッドの段の backtrace を CRuby の `<internal:...>` と比べていない、SystemStackError の段数の表示が CRuby と違う）
  - 再帰した構造（rec-1、2026-11-27）: `inspect` / `join` / `flatten` / `==` / `eql?` / `hash` / `puts` に CRuby の `rb_exec_recursive` と同じ guard。たどり中の表は `builtins.rs` の thread-local（object の id で持つ、LIFO の `Vec`）。**Fiber の段で Fiber ごとの文脈に移すこと**（Fiber の切り替えで LIFO が崩れる）。残り: `recursive_hash_eq_1122b.rb`（Struct）、`recursive_and_lazy.rb`（`Array#<=>` / `Object#<=>`）、`array_1124c.rb` は止まらなくなったが Encoding と `to_str` / `to_ary` の coerce が無く DIFF、`Hash#hash` は id のまま（内容でない）
  - [x] Fiber（fiber-1、merge 39f4ad9。saruby 式、`unsafe` は `fiber_os.rs` の 10 操作で docs/unsafe.md に記録。Optcarrot は Fiber の避け方なしで `-f 180` が checksum 59662（agent の 2 回）。切り替え 1 往復 1,485 命令・約 550 cycles（CRuby 1,028 命令・約 290 cycles、開発機）。残り: 終わっていない Fiber を参照が無くなっても回収しない（表が root、`run_main` の終わりまで残る）、`Fiber#kill`・`Fiber[]` / storage・`blocking:`・scheduler・`#inspect`、`docs/unsafe.md` 2.1 の検査していない決まり 5 つ、Miri は流せない（naked asm）、x86-64 Linux だけ）
  - [x] oc-2（merge 74542a6）: 定数への多重代入（#3）、属性代入の式の値、`Object#method` と Method / UnboundMethod（#9、`method.rs`）、ブロックなしの反復が Enumerator を返す（#18、prelude の `Enumerator`、`next` / `peek` / `rewind` は Fiber で）。agent の報告: Optcarrot は避け方 #2・#4・#7 だけで `-f 180` が checksum 59662、`make test` PASS 2967、why.rb の ok 200 → 215。命令数は prelude が大きくなった起動の分で全ベンチ +3.6M（空のスクリプト 12.9M → 16.4M）、gcd はさらに約 +6M（原因は未調査）
  - [x] re-1（merge 2f028bc）: Regexp の間に合わせ（user 2026-11-27「もうちょっと待とうか」「間に合わせるためにインチキ実装くらい作ろうか」。`regexp_stub.rs`、自前のバックトラックの matcher、ASTrust のものが来たら置き換える）、MatchData、`$~` / `$1`..`$9` / `$&` など、`Kernel#Integer`。agent の報告: Optcarrot は本物の `Config::Parser` で起動し、残りの避け方は `opt.rb` の `MethodDef = Struct.new(...)`（`--opt` だけで使う）の 1 行と `require` の bundling だけ。`-f 180` が checksum 59662。`make test` PASS 2986 → 3396、why.rb の ok 215 → 236。命令数は起動の +160K だけ
  - [ ] re-1 の残り（間に合わせなので ASTrust の Regexp が来るまで最小限）: `$~` が Fiber ごとでメソッドのフレームごとでない（呼んだメソッドの match が呼び出し側の `$~` を上書きする。フレームごとにすると呼び出しの経路に触る）、`sub` / `gsub` / `scan` / `split(/re/)`、`MatchData#values_at` / `regexp`、`$~ =`、リテラルは評価のたびに Regexp を作る、`Regexp.new` の再定義がリテラルに効く、後読み・atomic・`\p{}`・`\k<n>` は NotImplementedError、matcher の 2 億 step の上限（超えると RegexpError）、`(a*)*b` のような入れ子の量指定は指数的、コンパイル済みの表（thread-local の cache）が無制限に伸びる（式展開した Regexp を作り続けると漏れる）。`docs/optcarrot.md` の #2・#4・#7 の記述は古い
  - [x] req-1（merge 65669b8）: `require` / `require_relative` / `load` / `-I` / `__dir__`、`$LOADED_FEATURES` / `$LOAD_PATH`、LoadError / SyntaxError（docs/require.md 10 章）。コードは leak の単位（段 1 で `Rc` も測った: leak は fib −2.96 %・tak −3.37 %・gcd −2.92 %・while ±0、`Rc` は fib +2.51 %・while +11.3 %、agent の各 3 回）。agent の報告: Optcarrot は lib をまとめずに `garuby shim.rb bin/optcarrot --benchmark -f 180 …` で checksum 59662（shim は `Struct` の代わり 3 行と `load ARGV.shift`）、`make test` PASS +10（同じ rubyharness の版で 3397 → 3407）
  - [x] oc-3（merge 26be0d1）: `Struct`（`Struct.new` は Rust、インスタンスの側の `struct.rb` は最初の `Struct.new` でコンパイル、起動の費用 0）と `-r`。**Optcarrot が素のまま動く**: `garuby bin/optcarrot --benchmark -f 180 examples/Lan_Master.nes` が checksum 59662（agent の 2 回、負荷のある開発機で 24.7 s / 23.1 s、参考値）。`make test` PASS 3407 → 3620（agent）
  - [ ] oc-3 の残り: 名前の無いクラスの名前は `name` / `to_s` / `inspect` で定数を探して付ける（定数の代入では付けない。`SetConstant` で付けると fib +1.5 %）ので、`class_name` を直接使うエラーの文面などには空の名前が出うる。同じクラスを 2 つの定数に入れたときにどちらの名前になるかは HashMap の順。`Struct.constants` に内部の `__Loaded` が見える、メンバーの値が `@a` の ivar（`instance_variables` に出る）、`Struct.new("Name")` とブロック、`hash` / `eql?` / `to_h` / `dup`、再帰した `inspect`。`-r` の一覧は thread-local（`Vm` に置くと fib +1.35 %、理由は未確認）。Optcarrot の `--opt` は `File.read` で止まる
  - [ ] req-1 の残り: `load` をループで回すと単位が漏れる（`Rc` にして GC で外すのは docs/require.md 8.2）、`LoadError#path`、`load` の `wrap`、`Rc` の版で while が +11 % の理由と leak の版で減った理由（未確認）、Optcarrot を GC stress で（`-f 1` でも 10 分を超えた）、symlink・別の Fiber から同時に require・`$LOADED_FEATURES` を Ruby から書き換えたとき。捕まえない例外の複数行のメッセージで `(Class)` の位置が CRuby と違う（もともと）。`why.rb` の正規化が `file:N:in '…':` に合わず `undefined method require` が別々に数えられる（`tools/`）。`build.rs` がビルド時に照合先の ruby（`~/ruby/install/master/bin/ruby`）に `rubylibdir` を聞いて埋め込む（無い機械では stdlib の道が空。`GARUBY_RUBYLIBDIR` / `GARUBY_REF_RUBY` で変えられる）。sp4 でビルドするときは確かめる。`Code` は `pool` を持って 152 バイト（テストの上限も 152）
  - [x] `require "rbconfig"` / `require "monitor"`（rbc-1、user 2026-11-28「saruby に合わせとくといいかな？」）: `require.rs` の `EMBEDDED` から読む（起動の費用 0、空のスクリプトの命令数は前後で同じ）。`monitor.rb`: Fiber を owner にした Ruby の `Monitor` と `MonitorMixin`（saruby の `monitor.rb` と同じ形）。`rbconfig.rb`: 固定の表（saruby の fallback と同じ。bindir / ruby_install_name は garuby 自身、rubylibdir などは照合先）。feature は `$LOADED_FEATURES` に照合先と同じ path で入り、2 回目は false。CRuby の既定の起動（RubyGems あり）は 1 回目から false、garuby は `--disable-gems` の形（1 回目 true）のまま
  - [ ] rbc-1 の残り: 照合先の本物の `rbconfig.rb` を流せない理由 = `RUBY_VERSION` / `RUBY_ENGINE` などの定数が無い、`File.dirname`、`String#chomp!` / `dup`、Regexp の `gsub`（ブロック付き、`RbConfig.expand`）、`Regexp.quote`、`String#[](regexp)`。`RbConfig.expand` / `fire_update!` と `$(var)` の展開は無い。Monitor: Thread が無いので `wait` は timeout なしだと ThreadError（CRuby は fatal）、timeout 付きは待たずに false、`obj.extend(MonitorMixin)` は `extend` が無くて通らない、`Thread::Monitor` / `Thread::ConditionVariable` / `Mutex` が無い。`ThreadError` は monitor.rb が無ければ定義する。埋め込みは `$LOAD_PATH` より先に当たるので、`-I` の先に置いた自前の `monitor.rb` / `rbconfig.rb` を読まない（lead がマージで気づいた）。`__rbconfig_paths` が Kernel の private メソッドとして見える
  - [x] core-8（merge b2e5526）: 隣り合う文字列リテラルの式展開（why.rb 74 ファイル）、`for` ループ（18）、`Class.new(sup) { }` / `Module.new { }`（85、CRuby の `CREF_PUSHED_BY_EVAL` に当たる eval scope）、`Kernel#extend`（33、`include A, B` の順も直した）、定数の `op=` / `||=` / `&&=` と `ShareableConstantNode`、`alias $a $b`（隠しメソッド `__alias_global`、YARV の `core#set_variable_alias`）、Proc の中の `break`、block の中の `def o.x` / `class m::C` のコンパイラの panic。agent の報告: 同じ rubyharness の版（81fe9ce）で `make test` PASS 3663 → 3835、why.rb の ok 247 → 269（ok から落ちたもの無し）、命令数 fib −1.2 %・tak −1.3 %・gcd 約 −1.2 %・while ±0（減った理由は未確認、`slow_op` の配置の副作用と agent は推測）。builtin を 2 つ足した（`Kernel#extend`、`__alias_global`）
  - [ ] core-8 の残り: `for *a in c`（左右が空、1 ファイル）、`Class.new` の `inherited` hook と Module の子クラスの `.new`、ブロックの中のクラス変数（CRuby と未比較）、`extended` hook と `prepend`（21 ファイル）、特別なグローバル変数の型検査（`$stdout = 1`、`$/ = 3` の TypeError）・`global_variables`・`English`、別名があると `set_global` が毎回空かを見る、定数の `already initialized constant` の警告と `shareable_constant_value` で freeze しない、Proc の `break` の生存の判定が block の 5 つの値の比較（同じメソッドのフレームで同じリテラルの後の呼び出しに break しうる、CRuby は LocalJumpError、未検査）、`break from proc-closure` の backtrace に `Proc#call` の行が余計。lead がマージで気づいたもの: `eval_scopes` / `eval_index` / `crefs` が（クラス, 外のスコープ）ごとに伸び続ける（`Class.new { }` をループで回すと漏れる）、`__alias_global` に Symbol でないものを渡すと `unreachable!()` で panic（`send(:__alias_global, 1, 2)`）。`slow_op` が小さな変更に敏感（DefineMethod の分岐で fib +200M など、agent が 3 つ避けた。commit message に記録）。**core-9 で済み**: `for *a in c`、`inherited` / `extended` hook と `prepend`、`__alias_global` の panic（TypeError に）
  - [x] core-9（merge fe2846d）: `RUBY_VERSION` / `RUBY_PLATFORM` / `RUBY_RELEASE_DATE` / `RUBY_PATCHLEVEL`（ビルド時に照合先から）・`RUBY_ENGINE = "garuby"`・`File::SEPARATOR` / `ALT_SEPARATOR` / `PATH_SEPARATOR`、`define_method`（block / Proc / Method / UnboundMethod、`Method::Proc` と `Vm::bmethods`、フレームの `BMETHOD`）・`define_singleton_method`・`Module#instance_method`・main の `define_method`・`def` の外の引数なし `super` の RuntimeError、`singleton_class` / `singleton_methods` / `singleton_class?`、`Module#prepend`・`included` / `extended` / `prepended` / `inherited` hook・`ancestors` / `included_modules`、`Exception#backtrace`、ブロック付きの `class_eval` / `module_eval` / `class_exec` / `module_exec` / `instance_eval` / `instance_exec`、`for *a in c`、`BasicObject`（Object の superclass、`initialize` / `==` / `equal?` / `!` / `!=` / `__send__` / `instance_eval` / `instance_exec` / 既定の `method_missing`）。すべて「テストに要る最小限」の builtin として足した。BASSAN の命令は変えていない。agent の報告: why.rb の ok 271 → 309（rubyharness 846785f）、命令数は全ベンチ +0.3〜0.5M（起動の費用）。agent の終わりの関門は memory 不足で止まり、lead の m20 で取った
  - [ ] core-9 の残り: bmethod の `Method#inspect` に引数と場所が無い、bmethod の中のブロックの label が `block (2 levels) in A#m`（CRuby は `<class:A>`）、`bmethods` と eval scope を解放しない（クラス自体も解放しないので一緒に）、特異クラスの特異クラスは NotImplementedError、`singleton_methods` の順が intern 順（CRuby はメソッド表の順）、prepend したモジュールが include したものを展開しない（`include` と同じ欠け）、`method_added` hook を呼ばない、`Exception#backtrace` は毎回新しい Array・`set_backtrace` / `backtrace_locations` / 3 引数の `raise` が無い、String の `class_eval` / `instance_eval` は `eval` が要る（85 の fileutils は `private_instance_methods` と String の `module_eval` で止まる）、`Symbol#<=>` / `String#sub` が無い、`BasicObject#__id__` が無い、照合先なしでビルドすると `RUBY_VERSION` など 4 つが未定義（sp4 で確かめる）、`tools/why.rb` が `file:N:in '…':` を落とさず同じ理由が分かれる（req-1 の残りと同じ）。agent の数え方で ok から落ちた 3 ファイル（`cvar_toplevel_block_1028`、`instance_eval_str_cvar_1120` / `_nested_1121`）は String の `instance_eval` の NotImplementedError が bare `rescue` で拾われないため（もとから出力は違っていた）
  - [ ] core-9 のマージで lead の m20（rubyharness 561422f）が STRESS で新しく timeout した 2 つ（known-hangs には足していない）: `super_duplicate_module.rb` は素でも `W#initialize` の `super` が自分を呼び続けて SystemStackError（同じモジュールが ancestors に 2 回あるとき、`super` が最初の出現の後から探す。CRuby は iclass ごと。prepend が入って届くようになった。core-10 の項目 1 に渡した）。`fiber_pool_reuse_1122.rb` は `RUBY_PATCHLEVEL` で止まらなくなって 10,000 個の Fiber の Enumerator まで進み、STRESS で 5 分を超える（素は 1.2 s で `GC` 定数で止まる）。lead の推定（未計測）: 終わっていない Fiber を回収しない（fiber-1 の残り）ので GC のたびに全部をたどる
  - [ ] oc-2 の残り: `Enumerator.new { |y| }`（Yielder、why.rb で 7 ファイル）、引数付きの `Integer#step` が ArithmeticSequence でない、`StopIteration#result` を持たない、`size` が CRuby と違って nil のもの（`Range#step`、limit なしの `step`）、`Method#to_proc` の arity が -1、`attr_*` と prelude のメソッドの `Method#inspect` に場所が無い、モジュールの特異メソッドが `Module(Kernel)#puts` と出る。prelude を大きくした起動の費用（+3.5M 命令）と gcd の +6M の原因
  - [ ] 起動の費用: prelude を毎回 parse とコンパイルする（空のスクリプトで 16.4M 命令、oc-2 の後）。builtin を prelude に足すたびに全ベンチの命令数が上がる
  - **定数の参照に inline cache が無い**（fiber-1 の計測）: `lookup_const` が毎回 `ancestors` の `Vec` を作る。Fiber の往復の約 11 %（約 170 命令）、core-6 では gcd で目立った。下の「定数の探索に cache が無い」と同じ
  - [x] Fiber の設計（docs/frames.md 8 章。実装は上の fiber-1）。Optcarrot の `PPU#run` が `Fiber` を使う（ブロックの入れ子の中から中断）ので、Fiber の土台になる形で
  - [ ] Optcarrot を JIT なしで動かす。docs/optcarrot.md 4 節の分類で:
    - bi-1（2026-11-27、merge は下の「済み」）の残り: `step` のブロックなし（Enumerator が要る）、`pack` は `"C*"` だけ（ほかの書式は NotImplementedError = ScriptError なので `rescue => e` で拾われない。`to_str_mismatch_1122.rb` が「最後まで走る」から外れた）、`Integer#[]` の 2 引数・Range、`fill` のブロック、`tr` は受け手を UTF-8 として読み直す（不正なバイトは置換文字）、Integer のビット演算の命令化（YARV の `opt_and` / `opt_or` / `opt_ltlt`。`run` に触る）。既存の不具合: `1 + :a` の文面（CRuby は ":a can't be coerced"）、`String#inspect` の `\0`（エンコーディングが無い）、`include` したモジュールが取り込んだモジュールを祖先に含めない（`const_get` の中だけ探す）、循環した `include` を拒まない。上流の差: `Numeric#step` の比較できない step / limit の文面、`String#tr` の引数 1 つ、nil を Integer にするときの文面（master と 4.0.10 で違う）
    - [x] builtin（user の判断なしで足す分、Optcarrot に要る最小限。bi-1 で済み。`Object#method` だけ残り）: Integer の `& | ^ ~ << >> []`・`step`、Array の `fill`・`uniq!`（ブロック）・`slice!(s, n)`・`[]=(s, n, ary)`・`rotate!`・`pack("C*")`、String の `split`・`tr`・`bytes`・`sum`、Hash の `compare_by_identity`、Module の `const_get`、Object の `method`（Method オブジェクト）
    - [x] 中核: 定数への多重代入（ConstantTargetNode、oc-2）、Fiber（fiber-1）
    - [x] Float の最小限（user 2026-11-27「最小限を入れる」: flonum、四則演算・比較・`floor` / `round`・`to_s`・`"%.2f"`・`Process.clock_gettime`）。fl-1、merge 108236c。設計は docs/float.md。Optcarrot は Float の避け方を外して `-f 180` が checksum 59662（CRuby と同じ、agent の 1 回）。残り: Float の演算命令の速い経路、`Float::INFINITY / NAN / MAX`（9 ファイル）、`Math`（4）、`round(n)` / `floor(n)`（3）、`Float()`（3）、`Rational`（`2 ** -1`、RationalNode で止まるファイルが 12 → 43）、`Complex`、`divmod`、`coerce`、`Float#fdiv`、`%g` / `%a` / `%<name>` / `%{name}`、`Process.clock_gettime` は garuby の起動からの秒（CRuby は絶対の値。差は同じ）。新しく WCRASH: `hash_recursive`・`inspect_recursive`・`recursive_hash_eq_1122b`（FloatNode の先まで進んで、再帰した構造の Rust の再帰で落ちる。既存の `*_recursive` と同じ）。上流の差: 比較できないときの文面に master は ": coercion was not possible" が付く（4.0.10 は付かない。garuby は 4.0.10 の形）
    - [x] File の `binread`・`basename`・`extname`、ARGV（user 2026-11-27「3 つとも進める」。fa-1、efe33b1 で済み）。残り: ENOENT 以外の errno は `Errno::EACCES` などではなく `SystemCallError`、`File` は prelude の 3 つだけで実処理は Kernel の private な `__file_*`、スクリプトのパスは UTF-8 だけ。`docs/optcarrot.md` 2 節の「ARGV を渡す口が無い」は古くなった。上流の差: `File.basename(nil, 1)` の TypeError を master は suffix、4.0.10 は path から検査する（garuby は 4.0.10 と同じ）。Optcarrot は ARGV を読んだうえで、次は `FloatNode` で止まる
    - [x] `tests/run.rs` の子プロセスに 60 秒の timeout（fa-1、e3fcc7b）
    - [x] `require` / `require_relative` を実行時に読んでコンパイルする作り（設計は docs/require.md、req-0。実装は req-1、上）
    - Regexp は既定の起動では通らない（`--opt` と、コマンドラインの `-bf` 形の解析だけ。`config.rb:138`）

- [x] **user 依頼（2026-11-27）** `[P1][S]`（済み 2026-11-27、core-4 のマージ 69be3eb の直後の commit）: 「うん、消していいよ」— feature `gc_at_safepoint`（safepoint で GC する比較用の変種）を消す。
  - 経緯: user「え、Gc safepoint じゃない実装にするんじゃなかった？」に、既定は割り当て時 GC で、feature は比較用の変種と答え、「比較をもうしないなら feature ごと消して関門からも外せる」と提案した返事
  - 済み: CLAUDE.md のビルド構成と関門から外した。走行中の core-4 の agent にも伝えた
  - 残り（core-4 のマージ後に lead が行う。`vm.rs` が重なるため）: `crates/garuby/Cargo.toml` の feature、`vm.rs` の `cfg!(feature = "gc_at_safepoint")` の 2 か所と冒頭のコメント、`docs/gc.md` の記述、下の「GC」節の「safepoint 方式との比較」の項目を閉じる、`~/ruby/src/ideas/idea/gc-at-safepoint-not-alloc.md` に garuby 側で変種を消したことを書く

- **user 依頼（2026-11-27）** `[P1][M]`: 「テスト中の異常な待ちは生産性を下げるので注意してください」
  - 観測（2026-11-27、core-1 の agent のログ）: 1 機能ごとに関門を全部回して 28〜41 分（`make test` 6.5〜15 分、`make test STRESS=1` 17〜26 分）。約 2 時間半の作業のうち 2 時間強が関門の待ち。開発機は別 session の負荷で load 25〜30（16 コア）
  - 原因の候補（どれがどれだけかは未計測）: (1) STRESS の全体を commit ごとに回した、(2) ハングするテストが timeout まで待つ（通常 4〜5 本 × 15 秒、STRESS 7 本 × 120 秒: `puts_recursive_array`、`range_huge_walk2_1125`、`range_minmax`、`range_minmax_endless`、`array_1124c`、`array_join_recursive`、`deep_nested_eq_stack_1124` など）、(3) `JOBS ?= 2`（16 コア）、(4) 落ちたテストのコアダンプを apport が処理する
  - 済み: 関門の回し方を CLAUDE.md に書いた（commit ごとは触った範囲、全体と STRESS はまとめて 1 回）
  - `JOBS=8` で 1 回測った（2026-11-27 05:47〜05:59 JST、2c286b2、load 21〜37、core-2 の agent と同時）: `make test` 4 分 02 秒、`make test STRESS=1` 8 分 20 秒。`JOBS=2` のときは 6.5〜15 分と 17〜26 分（別の時刻・別の負荷で、反復なし）。→ user 2026-11-27「並列度は他のセッションも走ってるから低く行きましょう」: `JOBS` は 2 のまま、上げて回さない
  - 2026-11-27 11:1x JST: user「30分まわりっぱなしだけど意図的？」（STRESS の関門で `array_1124c.rb` が 120 秒の timeout まで回っていた）を受けて、timeout まで待つだけの既知の 6 本（STRESS は 7 本）を `tools/known-hangs.list` / `tools/known-hangs-stress.list` に入れ、Makefile の `SKIP_LIST` の既定にした（`make test SKIP_LIST=` で全部走る）。直したら行を消す
  - [x] （2026-11-27 20:32 JST 済み、user「まあいいよ」で rubyharness f5d95a2、ローカル commit のみ）`tools/run_specs.rb` が `*.tmp.rb` と `*_tmp_<pid>.rb` を集めない。**訂正**: 下で「別の実行が作った」と書いたのは違い、`toplevel_def_object_1103.rb` 自身が `__dir__` に書いて消すファイルで、並行する別の実行がそれを拾っていた。クラッシュした実行の残り（`syntax_check_warnings_tmp_*.rb` 7 本）もテストとして流れていた（計 8 本が外れるので、PASS の数は前後で比べるとき注意）。`t/hand` に残っている `argf_*` / `io_tmp_*` / `rp_tmp_*` は `.rb` でないので集まらない（消していない）
  - 2026-11-27 11:16 JST（core-5 のマージ後の関門）: `make test` の通常の実行が、集計の前に rubyharness の `run_specs.rb:78` の `Errno::ENOENT` で落ちた。読もうとした `t/hand/toplevel_def_object_1103_w.tmp.rb` は corpus の外から現れた一時ファイルで、別の実行（同じ `t/` を共有する他の session か agent）が作って消したものとみられる（未確認）。いまも 1 つ残っているが、lead が作ったものではないので消していない。rubyharness の側で、一時ファイルを corpus の外に置くか、glob から外す必要がある（上流の harness の話なので user に報告）
  - `uniprop_forms_1125p2.rb` の TIMEOUT（m13 の `--no-opt`、m14 の通常と `--no-opt` で 1 本）は garuby ではなく CRuby master の照合の実行が遅い（2026-11-27 lead が 1 回測って 102.9 s。garuby は 28 行目の RegularExpressionNode で 0 s で止まる）。Regexp が入って garuby がその先へ進むと、garuby の側も遅くなるか確かめる
  - 残り: ハングする既知のテストを `SKIP_LIST` に入れるか STRESS の timeout を縮める。ハングそのもの（再帰した Array の `puts` / `join`、大きい Range）を直す

積み残しの課題。分類ごとに、優先度順（P1 が先）。
計測の記録は `~/ruby/src/trials/`、案の採否は `~/ruby/src/ideas/` にある。

印の読み方（2026-11-27 の整理で付けた。見積もりなので lead が直す）:

- 優先度: `[P1]` いまの最優先「言語の中核を広げる」に効くもの、または user 依頼。`[P2]` CRuby 互換・設計の原則（`docs/current_goals.md` の 1〜3）。`[P3]` 性能・計測・保守（同 4、「低い優先度」）。
- 難易度: `[S]` 照合先がはっきりしていて数時間。`[M]` 1 日程度。`[L]` 設計か計測が要る。
- `[推定]`: 項目の文面から読み取れず、整理した agent が推定した印。
- 「要確認（stale?）」: 現状のコードと食い違いそうな項目。根拠を書いてある。消していない。
- 済みの項目は `docs/done.md`。

## 表現・命令

- [x] **`opt_*` を「無くても動く」ものにする** `[P1][M]`（済み 2026-11-27、opt-1、merge 39210fd。残り: fib / tak / gcd が 1 呼び出し約 1 命令（+0.15 %）増えた（`slow_op` の send の経路のレジスタ割り当て、callgrind で `run_body` は同じ）、`send(:block_given?)` と `method(:block_given?).call` は CRuby と比べていない、`defined yield` と super の site が `--dump` で仮の名前 `:+` を出す）（user 2026-11-27「YARV で opt_ は、『なくても動く』（なぜならただのメソッドだから）、というのがあります。bassan でもそうしたいな。」。決まりは CLAUDE.md の特有の注意）。lead が見たいまの状態（2026-11-27、72135bb）:
  - 演算子の 11 命令（`plus` 〜 `neq`）と `not`: 遅い経路は `Vm::binary` が `lookup_entry` でメソッドを引いて呼ぶ（可視性・`method_missing` は core-6 / core-7 で揃えた）。ただし inline cache が無く、send と同じ経路ではない。名前に `opt_` が付いていない
  - `block_given` 命令: 受け手なし・引数なしの `block_given?` を命令にしている。`block_given?` を再定義すると CRuby と違う（下の「`block_given?` を命令にしている」と同じ）。「無くても動く」にならない
  - Integer の再定義は `integer_redefined` のフラグ 1 つ（演算子ごと・クラスごとではない。Float の速い経路を足すときに要る）
  - やること: 名前を `opt_plus` などに、各 `opt_*` に send と同じ呼び出しの情報（名前・call site・inline cache）を持たせて遅い経路を send にする、コンパイラに `opt_*` を出さない切り替え（例: `--no-opt` か環境変数）を入れて `cargo test` と `make test` を両方で流す、`block_given` を `opt_block_given` 相当にする（`Kernel#block_given?` が再定義されていなければ速い経路）か send に戻す、再定義のフラグを演算子ごと・クラスごとにする
  - この後に足す `opt_and` / `opt_or` / `opt_ltlt` / `opt_aref` / `opt_aset` などは、この形で足す

- **命令名**: 演算子は YARV の `opt_*` に合わせる方針。今後足す `ltlt`、`aref`、`aset`、
  `length`、`size`、`empty_p`、`succ` なども YARV の名前で。（方針）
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

- **builtin の呼び出しでフレームを積む費用が 1 回 25 命令** `[P3][M]`（control frame stack の段 4、ec78f19。見積もりは約 15 命令。`array_access.rb` +4.0 %、`aryidx.rb` +4.4 %、`block.rb` +1.8 %、命令数）: user 2026-11-27「今のままでよくて、TODO にいれときましょう」。内訳（agent の逆アセンブル）は深さの検査、`Vec::push` の容量の検査、項目の store 10 個、長さの store、pop。案: (1) builtin のフレームは backtrace に要る項目だけを書く軽い形にする、(2) builtin はフレームを積まず、入れ子の `run` に入るときだけ名前を残す（1〜2 命令の見込み、builtin をまたいだ情報は弱くなる）。`Frame` は 48 バイト（56 バイトだと fib / tak / gcd が少し多く、builtin は 2 命令少ない）

- **夢の選択肢: Rust から VM を一切起動しない** `[P3][L]`（user 2026-11-27「まぁつまんなくはあるんだよね。『絶対に Rust からの VM 起動を許さない』と extreme を狙うのはアリ。だけど、ASTrust と比較しづらくなるから、いいかな。TODO に夢的選択肢としてかいておいて。」）: builtin（Rust）が Ruby のメソッドやブロックを呼び直す経路を無くす（ブロックを呼ぶもの・callback を呼ぶものを Ruby で書くか、Lua の `lua_callk` のように VM に続きを返す形にする）。そうすれば Fiber の切り替えは VM の列の入れ替えだけになり、機械スタックの切り替えも unsafe も要らない（mruby に近い作り。mruby は C 関数をまたぐ yield をエラーにしている）。採らなかった理由: ASTrust（Fiber ごとの機械スタック）と比べにくくなる。今回は saruby 式を採った（docs/current_goals.md）

- **control frame stack** `[P1][L]`: Ruby の 1 呼び出しが Rust の 1 再帰で、backtrace・非局所脱出・Fiber・deopt の土台がない。
  Ruby の 1 呼び出しが Rust の 1 再帰。深さ 10,000 で
  `SystemStackError`、1 GB のスタックのスレッドで動かしている。backtrace、非局所脱出、
  Fiber、deopt の土台になるので早めに。
- **呼び出しの経路が重くなった** `[P3][L]`: 機能を足すたびに、使わない呼び出しも遅くなった（fib で約 100 命令/呼び出し増）。
  ブロック・省略可能引数・super を足すたびに、それらを使わない
  呼び出しも遅くなった。fib で 1 呼び出しあたり約 100 命令増（1c3d621 → 658ca62）。
  `Frame`（5 項目）の値渡し、UNDEF の fill、`class_of`、`slow_op` 経由の呼び出しなどが候補で、
  内訳は未特定（`~/ruby/src/trials/2026-11-26-garuby-call-path`）。
- **1 命令あたりの機械語が多い** `[P3][L]`: loop は 1 反復 9 命令で約 266 機械語命令。
  loop は 1 反復 9 命令で約 266 機械語命令（LTO あり、
  線形コード、658ca62）。レジスタアクセスの境界チェック、`Op` の 16 バイト読み込みなどが候補。
  未測定。`run` が大きくなるとホットな変数がスタックに落ちる（6c1d403 で loop +9 %）ので、
  `run` には単純な命令だけを置き、ほかは `slow_op` に出す形を保つ。
- **Integer 再定義チェック** `[P3][M][推定]`: 演算子命令ごとにフラグを読むコスト（fib +2.9 %、loop +6.0 %）を通常経路から消したい。
  演算子命令ごとにフラグを読む（命令数で fib +2.9 %、
  loop +6.0 %）。再定義時に Op 列を書き換える、などで通常経路から消せる。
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
  - [x] （oc-2 で済み）**属性代入の式の値が違う**: `p(a.foo = 5)` と `p(a[1] = 2)` が setter の戻り値を出す（CRuby は 5 と 2）。コンパイラが `CALL_NODE_FLAGS_ATTRIBUTE_WRITE` を読んでいない。テストで多そう
  - `alias $a $b`（AliasGlobalVariableNode、2 ファイル。どちらも `$0`・`$;` の特殊なグローバルの別名で、ふつうのグローバルだけ入れても通るファイルが無い。新しい命令が要る）
  - `$@` の読み取り専用（`Exception#backtrace` が要る）
  - `method_missing` を多用する負荷の時間は未計測（毎回 `send_miss` と `lookup` を通る）
  - `tests/run.rs` は子プロセスを timeout なしで起動する。ハングすると `cargo test` が止まる（core-6 で 17 分止まった）。`timeout` で包むか `wait_timeout` を使う
  - garuby に BasicObject のクラスが無いので、既定の `method_missing` は Kernel にある

- **core-6（2026-11-27、e5b92bc）の残り** `[P1][M]`: core-1〜5 の残りを片付けたときに残したもの（agent の報告と lead の監査）。
  - `method_missing`: `def method_missing` を持つファイルが 61（grep）。core-N の残りに無かった大きな残り
  - `$@`（`Exception#backtrace` が要る）、`raise` が `cause` を入れること
  - ブロック引数の自動展開（`|a, b|` に Array でない値 1 つ）で `to_ary` を呼ぶこと（yield のホットパスなので見送った）
  - 演算子の可視性は「レシーバが self と同じ値か」で判定している（`x = self; x + 1` も通る。CRuby は構文で `self` と書いたかを見る）
  - `alias $a $b`（`$;` `$/` `$~` などの特殊なグローバルの表が要る）、`defined?($1)` / `defined?($&)`（Regexp）
  - `$!` はふつうのグローバル変数として持つので、`$! = x` が代入できてしまう（CRuby は読み取り専用）（lead の監査）
  - `get_constant` が参照のたびに `ancestors` の Vec を作る（gcd で目立つ。core-6 で gcd が −180M になったのはこの経路の判定が 1 つ減ったため）
  - 起動時のコストは prelude の大きさにほぼ比例する（18 行で約 0.2M 命令）
  - 上流の差: `to_ary` が Array 以外を返したときの TypeError の文面が master は "can't convert X into Array"、4.0.10 は "to Array"（garuby は master に合わせた）
  - rubyharness の `t/hand/` に `syntax_check_warnings_tmp_*.rb` が 4 本残っていて、テストとして拾われている（共有の harness の話。先頭の user 依頼の ENOENT の件と同じ根）

- **core-5（2026-11-27、1e98dda）の残り** `[P1][S]`: パターンマッチを入れたときに残したもの（agent の報告）。
  - rescue したときに `$!` が設定されない（`pattern_outer_bind_deconstruct_cache` はこれだけで落ちる。core-3 の残りの「`rescue` 修飾子などが `$!` を設定しない」と同じ）
  - `respond_to?` が `respond_to_missing?` を見ない（`pattern_respond_to_missing_1024`）
  - `NoMatchingPatternKeyError#key` は key が無いとき nil を返す（CRuby は ArgumentError）
  - 対象なしの `case/in` は unsupported
  - パターンの要素は deconstruct した Array に `array_element` などで触る（CRuby は `[]` を send。`[]` を再定義した Array の subclass でだけ違う）
  - パターンのファイルの次の止まりどころ（範囲外）: Struct / Data、Float、Regexp、refinements、`Exception#backtrace`、`detailed_message`、`Module.new`、`Class#<`
  - 命令数の測定で、gcd の 1 回が +78M 命令になった。agent の推測は定数の表（std の `HashMap`、プロセスごとに hash の seed が変わる）の衝突で、確かめていない。決まった seed の hasher にすれば命令数の比較が安定するはず

- **core-4（2026-11-27、69be3eb）の残り** `[P1][M]`: `def` の中の `def`・`undef`・可視性・`alias_method`・Proc の中の `yield`・ブロックの中の引数なし `super` を入れたときに残したもの（agent の報告と lead の監査）。
  - 可視性は二項演算子の遅い経路と、builtin からの `Vm::send` では検査しない（CRuby は `+` なども検査する）
  - メソッドの中で引数なしの `private` を呼ぶと、使われない default visibility の項目が残る（害はないが CRuby と違う）
  - protected なメソッドは inline cache に入れない（`self` で答えが変わるため）。呼ぶたびに探索する（lead の監査、未計測）
  - ブロックを持つメソッドの中で Proc / lambda を作るたびに、メソッドのブロックも Proc にして `ProcData::outer` に持つ（`block_to_proc` が再帰で割り当てる）。同じブロックから作るたびに別の Proc になる（CRuby は環境を逃がすのは 1 回）（lead の監査、未計測）
  - 特異クラスを持つオブジェクトのエラー文面が "an instance of X"（CRuby は `#<X:0x…>`）
  - `module_function` と、その区間の `attr_*` は CRuby と一部違う
  - KeywordHashNode の 11 ファイルは `IO.popen([..., err: …])` で、次は Regexp と IO で止まる
  - この辺りのテストの次の止まりどころは範囲外の builtin: `private_instance_methods`、`public_method_defined?`、`instance_method`、`method`、`define_method`、`extend`、`class_eval`、`NoMethodError#name`、`$!`
  - why.rb の上位（core-4 の後）: Regexp 393、Float 332、CaseMatchNode 13

- **core-3（2026-11-27、4a845e1）の残り** `[P1][M]`: Splat・分解・クラス変数・補間つき Symbol・`...` を入れたときに残したもの（agent の報告と lead の監査）。
  - メソッドの中で作った Proc の中の `yield` / `g(...)` からメソッドのブロックが見えない（`ProcData` が外側のブロックを持たない。下の P2「外に出た Proc の中の `yield`」と同じ）
    - 重複: 外に出た Proc の中の `yield`（P2）
  - ブロックの中の引数なし `super`（5 ファイル）。引数なし `super` と、分解する仮引数 / `it` の組み合わせ
    - 重複: 引数なしの `super` はメソッド本体の中だけ（P2）
  - splat でない `f(**h)` で `h` が空のとき、`{}` を位置引数として渡す（CRuby は何も渡さない。splat の経路だけ直した）
  - 多重代入・仮引数の分解の右辺に `to_ary` を呼ばない
  - クラス変数の "is overtaken" の RuntimeError が無い
  - `rescue` 修飾子などが `$!` を設定しない
  - `alias $a $b`（該当 2 ファイルは `$0`、`$;` の別名で、特殊なグローバルの別名の表が要る）
    - 重複: core-1 の残りの `alias $a $b`
  - `intern` 命令は UTF-8 でないバイト列を置換文字に変えてしまう（`String::from_utf8_lossy`、lead の監査）
  - 多重代入の `*rest` の前後の左辺は各 65,535 個まで（超えるとコンパイラが panic、`pack16`）
  - why.rb の次の上位（core-3 の後）: `def` の中の `def` 15、`undef` 15、CaseMatchNode 13、KeywordHashNode 13
    - 重複: `def` の中の `def`（P2）、`extend`、`prepend`、`alias`、`undef`、`private` などの可視性（`undef`）、多重代入、文字列補間、`when *list`、`case ... in`（CaseMatchNode）

- **core-2（2026-11-27、845a1d1）の残り** `[P1][M]`: 引数まわりを入れたときに残したもの（agent の報告）。
  - `super` からのキーワード引数、`f(*a, k: 1)`、ブロックの `**{}`（CRuby は空の Hash を落とす）はまだ正しくない
    - 重複: キーワード引数は Ruby 2 に近い形（P2）
    - 要確認（stale?）: `f(*a, k: 1)` は core-3 の 0bfd225、`super` のキーワードは 9c6a003 で入った（`docs/done.md`）。ブロックの `**{}` は未確認
  - `&:sym` で渡したブロックはキーワード引数を位置引数で渡す
  - 引数の分解（`|a, (b, c)|`、`def f(*a, (b, c))`、MultiTargetNode、25 ファイル）、`...` の転送（ForwardingParameterNode、12 ファイル）、匿名の `*` / `**` 引数
    - 要確認（stale?）: 引数の分解は b6df9eb、`...` の転送は 9c6a003、匿名の `*` / `**` は 0bfd225 で core-3 に入った（`docs/done.md`、`docs/current_goals.md` の「済み」）
  - `def` の中の `def`（12 ファイル。下の P2 の項目と同じ）
    - 重複: `def` の中の `def`（P2）
  - `g(&)` は呼ぶたびに Proc を作る
  - `Code::block_level` を u16 にした（`Code` を 128 バイトに保つため）。ブロックの入れ子が 65,536 を超えるとコンパイラが panic する
  - 命令数はベンチ 4 本（fib / while / tak / gcd）だけ測った。ブロック呼び出しと `*rest` を持つメソッドの呼び出しは未計測

- **core-1（2026-11-27、2c286b2）の残り** `[P1][S]`: `&.`・`defined?`・`__FILE__`・`alias` を入れたときに残したもの（agent の報告。ファイル数は `why.tsv` の grep）。
  - `private` / `public`（17 ファイル）と `alias_method`（12 ファイル）。可視性が無いので、private な `m` への `defined?(obj.m)` が "method" になる（CRuby は nil）
    - 重複: `extend`、`prepend`、`alias`、`undef`、`private` などの可視性（P1）
  - `alias $a $b`（2 ファイル）、`__dir__`（約 17 ファイル。CRuby ではメソッド）、`$x += 1`（GlobalVariableOperatorWriteNode、7 ファイル）
    - 重複: core-3 の残りの `alias $a $b`
    - 要確認（stale?）: `$x += 1` は f818ba4（core-3、`$x op= v`）で入った（`docs/done.md`）
  - `defined?(@@x)`、`defined?($1)`、`defined?($&)` は unsupported のまま
  - `String::Comparable`（GetConstantFrom）が Object 経由で見つかる（CRuby は NameError）。`defined?` の側だけ Object を除いている
  - `defined?` と `__FILE__` の String を毎回作る（CRuby の `defined?` は frozen な String を返す）
  - `alias` のシンボルが補間のとき（`alias :"a#{x}" b`）は unsupported
  - `docs/bassan.html` の表に `singleton_class` と `get_constant_from` が無い（core-1 より前から）。見出しの「jissan commit 7a9f37f / 命令 31 種」と、5 章・5b 章・9 章の「まだ無い」の記述（Proc、ヒープ、`raise "msg"`）も古い（2026-11-27 の republish で確認）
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
  重複: 「core-2 の残り」「core-3 の残り」の `def` の中の `def`
- **外に出た Proc の中の `yield`** `[P2][M][推定]`: `proc { yield }` が LocalJumpError になる（CRuby は呼び出し元メソッドの block を呼ぶ）。
  Proc に作られたメソッドの block を持たせていないので、
  `proc { yield }` を呼ぶと LocalJumpError になる（CRuby はそのメソッドの block を呼ぶ）。
  重複: 「core-3 の残り」の外に出た Proc の中の `yield`
- **Proc の残り** `[P2][M][推定]`: `define_method`、`instance_exec`、`curry`、`Method` など多数が無い。
  `define_method`、`instance_exec` / `instance_eval`、`curry`、`>>` / `<<`、
  `Method` オブジェクト（`method(:f)`）、`Proc#parameters`、`Proc#==`、
  `proc` に渡したブロックの `return` の
  orphan 判定以外の細部（`break` は常に LocalJumpError）。
  （ブロックの `&b` 引数とキーワード引数、匿名の `&` は上の「メソッド・ブロックの引数の残り」へまとめた。
  2026-11-27 に確認: `define_method` / `parameters` / `method` は NoMethodError）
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
  そのオブジェクトへの send の inline cache は外れる（cache は class で引く）。
- **定数の残り** `[P2][M][推定]`: `const_get` 系、`A::B ||= v` などが無い。
  `Module#const_get` / `const_set` / `constants` / `const_defined?`、
  `Module.nesting`、`const_missing`、`autoload`、`A::B ||= v` などの演算代入
  （ConstantPath*WriteNode）、多重代入の `A::B` 先（ConstantPathTargetNode）、
  `private_constant`、定数の再代入の警告、メソッドの中の定数代入を SyntaxError にすること、
  `X = Class.new` で名前が付くこと。
- **引数なしの `super` はメソッド本体の中だけ** `[P2][M][推定]`: ブロックの中では未対応。
  （ブロックの中では未対応）
  重複: 「core-3 の残り」のブロックの中の引数なし `super`
- **`raise "msg"`、`e.message`、`e.backtrace`** `[P2][M]`: `e.backtrace` が無い。
  String と backtrace が要る。
  （要確認（stale?）: `raise "boom"` と `e.message` は 2026-11-27 に CRuby master と一致した（String は `c879b0d` で
  入っている）。`e.backtrace` は NoMethodError のまま。「例外の表示」の最後の項目と対）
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
  後ろから探す。深い再帰の中で外れた Proc の `return` は遅い。
- [x] **`block_given?` を命令にしている**（済み 2026-11-27、opt-1: `opt_block_given` と builtin `Kernel#block_given?`） `[P3][M][推定]`: 再定義されると CRuby と違う。
  受け手なし・引数なしの `block_given?` は
  `block_given` 命令にコンパイルする（再定義されると違う）。`Kernel#block_given?` を
  呼ぶ側のフレームの block を見られるようにすれば send に戻せる。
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
  （7.3、案 2）に替える。
- [x] **safepoint 方式との比較** `[P3][L]`（閉じた 2026-11-27: user の判断で feature `gc_at_safepoint` を消した。案は ideas に未計測のまま残す。下の「ファイルが無い」は誤り: `~/ruby/src/ideas/idea/gc-at-safepoint-not-alloc.md` はある）: `gc_at_safepoint` feature の速さを測る。
  既定は ASTro / ASTrust と同じ割り当て時 GC。`gc_at_safepoint`
  feature で safepoint 方式にできる（builtin は両方で正しい規約で書く）。どれだけ速くなるかを
  将来測る（`~/ruby/src/ideas/idea/gc-at-safepoint-not-alloc.md`）。
  （2026-11-27 に確認: `~/ruby/src/ideas/idea/` に `gc-at-safepoint-not-alloc.md` は無い。`ideas/` 以下に `garuby-*` は
  `measuring/garuby-release-lto.md` と `shipped/garuby-linear-code.md` だけ。要確認（stale?））
- **外部メモリ（external bytes）を数えていない** `[P3][S][推定]`: Bignum を入れるときに要る。
  ASTro は GMP などの外部割り当ても閾値に
  足す。Bignum を入れるときに要る。

## 例外の表示

- **backtrace は例外が抜けてきたフレームだけ** `[P2][L]`: CRuby は raise の時点のスタック全体で、rescue して別フレームで raise し直すと違う。
  CRuby は raise の時点のスタック全体。
  rescue して変数に入れておき、別のフレームで raise し直すと違いが出る。`e.backtrace` は
  Array / String が要るので未対応。
  （要確認（stale?）: Array / String は入っている。`e.backtrace` 自体は未対応のまま（2026-11-27 に確認）。
  「Ruby の機能」の `e.backtrace` の項目と対）
- **SystemStackError の深さ** `[P3][S][推定]`: garuby は 10,000 段で打ち切る。
  garuby は 10,000 段で打ち切る（CRuby は約 10,900 段、
  ネイティブスタックの大きさで決まる）。control frame stack を入れるときに見直す。
- **backtrace の段を例外ごとに String で作る** `[P3][M][推定]`: ラベルの `format!` が例外を制御に使うループで重い。
  例外が handler の無いフレームを抜けるたび、
  ラベル（`Object#foo` など）を `format!` する。例外を制御に使うループでは重い。
  ラベルは（関数, 所有クラス, 名前）のまま持ち、表示するときに作る形にする。
- **`Did you mean?`**（did_you_mean）と error_highlight は出さない `[P3][S][推定]`: テストの期待値は
  `ruby --disable-error_highlight` で作っている。

## 計測

- **sp4 での計測** `[P3][M]`: 例外対応・線形コード・命令追加の版を CRuby と並べて測る。
  例外対応・線形コード・命令追加の版を、sp4 で CRuby と並べて測る。
  これまでの時間は sp3（garuby 同士）と開発機の命令数だけ。
- **ベンチを増やす** `[P3][M]`: fib / tak / loop / gcd の 4 本は全部 Fixnum と呼び出しだけ。
  いまは fib / tak / loop / gcd の 4 本で、全部 Fixnum と呼び出し。
  例外を実際に投げるもの、クラスとメソッド探索が効くもの、ブロック（`times` の中で捕捉変数を
  更新する）を足す。
- **LTO の時間での裏取り** `[P3][S]`: 命令数では 6〜14 % 減。時間では未計測
  （`ideas/measuring/garuby-release-lto.md`）。

## 環境

- **Bash の sandbox が動かない** `[P3][L][推定]`: `apply-seccomp: ... Permission denied`（nested userns の制限）。
  作業はすべて sandbox を外して実行している。
