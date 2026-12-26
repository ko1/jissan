# TODO

積み残しの課題。いまの目標は `docs/current_goals.md`、いまの状態は `docs/status.md`。済んだものは `docs/done.md`、計測の記録は `~/ruby/src/trials/`、案の採否は `~/ruby/src/ideas/`。

- 優先度: `[P1]` 誤った結果・ハング・よく使う機能の欠け、または JIT の次の一手。`[P2]` CRuby との違い、効くと分かっている性能。`[P3]` 端の違い・保守・効きが小さいか分からない性能。
- 大きさ: `[S]` 照合先がはっきりしていて数時間、`[M]` 1 日程度、`[L]` 設計か計測が要る。
- 「旧 L31」は、2026-12-24 の整理の前の行番号。経緯と計測の細部は `git show 9543ee4:docs/todo.md` のその行にある（省いた数字は当時のもの）。
- 「確認 12-24」は、2026-12-24 に master 9543ee4 の binary と CRuby master で確かめた（`--jit` の有無で結果が違うものは無かった）。印の無い項目は確かめていない。
- 書き方: 何が・どこで・actual / expected・次の一手。済んだら `[x]` にして done.md へ移し、残りは別の項目にする。`ruby tools/check_todo.rb` を 0 件にする。

## いまの作業と次

- [ ] **ランタイムの操作を軽くする**（user 2026-12-26「色々ランタイムの最適化が足りてなさそう。koruby を参考にしてください」）。よく使う 120 の操作で、CRuby のインタプリタより 2 倍以上重いのが 29、koruby より 2 倍以上重いのが 52（表と順番: trials/2026-12-26-garuby-runtime-ops）。重いものの多くは Ruby で書いた組み込み。順に: Struct（`new`・読み書き・`==`）→ block の要らない Array / Enumerable（`sum`・`inject(:+)`・`min` / `max`・`uniq`・`zip`・`tally`）→ block を渡すもの（`select`・`group_by`・`inject {}`・`sort_by`。JIT は `each` と同じ埋め込みに乗せる）→ String（`tr`・`index`・`format`・`upcase`）→ `Enumerator#next`・lazy・Fiber。1 つずつ、`tools/jitfuzz/odd_args.sh` と rubyharness で CRuby と並べ、同じ表を前後で出す。
- [ ] `[P1][M]` 要旨: Rails のメモリの内訳を調べる（docs/status.md「メモリ」）。1,000 リクエストの後の最大 RSS が actual 227 MB（`--jit` 254）/ CRuby 4.0.10 109。生きている object は約 8 MB で、残りの bytecode・AST の byte 列・inline cache・表のどれが多いかを数える。その後に、GC の 2 つの領域（Optcarrot 95 MB / CRuby 53）をどうするか。
- [ ] `[P2][S]` 要旨: 12-24 から 12-26 の間に時間が約 2〜3 % 増えたもの（sp4。`--jit` の fib・tak・alloc_small、素の tak・yield・fib・alloc_small）の原因。候補を決めずに、間の merge で cycles と命令数を並べる。
- [ ] `[P1][S]` 要旨: gem が止まる誤り 2 つ（12-26、ruby-bench の mail と rubocop。master 8772c90 でも同じ。再現: trials/2026-12-26-garuby-status/gem_bugs.sh）。(1) Rust で書いた `initialize` が public: `Array`・`Hash`・`String`・`Exception`・`NameError`・`FrozenError` の `public_instance_methods(false)` に `:initialize` が出る（expected: private）。`DelegateClass(Array)` が `initialize` まで委譲し、`new` が ArgumentError "not delegated"（mail）。(2) 凍結した Set の `hash`: `Set[:a].freeze.hash` が actual FrozenError / expected 値（set.rb が循環の印を ivar に書く。rubocop-ast）。ほかの組み込みの Ruby でも、凍結した受け手に ivar を書く所を探す。
- [ ] `[P1][M]` 要旨: ruby-bench の gem の項目を動かして測る（docs/status.md。12-26 に試しの木で流した: この機械の CRuby で動く 13 本のうち 10 本が同じ結果。mail・rubocop は上の誤り、activerecord は環境）。rubygems / bundler と `Marshal` は boot2、`Thread` は thr1、socket は sock1 が入ってから。動かないものは理由を一覧に。
- [ ] `[P2][S]` 要旨: コマンドの option の欠け（12-26 確認）。`-W0` / `-W1` / `-W2` と、program を標準入力から読む形（`ruby -`・引数なし）が actual `No such file or directory` / expected 動く。
- [ ] `[P2][S]` 要旨: よく使うのに無いもの（12-26、todo_probe）。`DATA`（`__END__`）、`pp`（`require` なし）、`__callee__`、`ENV.select` / `slice`、`Range#bsearch`、`Range#overlap?`、`Integer#[]` の範囲、`Random.random_number`、`Fiber#blocking?`。
- [ ] `[P3][S]` 要旨: 例外が、String でない message の object を持ち続けない（jit-pic 2026-12-25、素のインタプリタでも）。`f = File.open(..); f.flock(..); raise ArgumentError, f` を `rescue => e` した後、`GC.start` で file が閉じる（actual: ロックが外れる、expected: e が生きている間は残る）。文字列にして持つためと見られる（コードは未確認）
- [ ] `[P2][M]` 要旨: IO の残り（io-2 2026-12-25、docs/io.md 6 の「CRuby と違う所」）。`xml: :attr`、`IO::Buffer`、`rlimit_*:`、`fork`、epoll / io_uring の engine（形だけある）、C 拡張の `rb_thread_fd_writable`・`rb_nogvl` を blop に載せる（`__io_wait`・`Vm::blop_wait` が口）、`ARGF` の `inplace_mode`、`Process.detach` の Thread（束 6）。
- [ ] `[P1][M]` 要旨: IO を行と文字で読む速さ（io-2 の merge の後の最初の作業、lead 2026-12-25）。1 行あたりの命令数（起動を含む）: `while f.gets` 8,987（CRuby 2,136）、`gets(chomp: true)` 12,678（3,328）。変換つきの `each_char` は 1 文字 8〜10 µs。`__line_args`・keyword・`$.`・`$_`・`Vec` の写しが候補（まだ測っていない）。
- [ ] `[P3][S]` 要旨: 変数が離した object が残る形（rev-io2-a の `r3_two_nil` の `go`・`r2_release` の 12・15・20・23。残るのは 1〜3 個で溜まらない）: 呼ぶ側の引数の register（`f(File.open("x"))` で、f が引数の変数に nil を入れても呼ぶ側の一時の値が残る）、loop の後の `l = m = o = nil`、`l = c ? mk : l` の loop の後の `l = nil`。
- [ ] `[P3][S]` 要旨: 子 process の小さいもの（rev-io2-a）: handler が例外を投げ続けると、子のために開いた fd が残る（`q_leak.rb`）、`spawn` に要る空き fd が CRuby より 1 つ多い（`/dev/null` を 1 つ開くため）、`read(1 << 40)` が NoMemoryError でなく中身を返す（違いとして残してよい）。
- [ ] `[P2][S]` 要旨: IO の周りで無いもの（rev-io2 の壊す側、再現は trials `2026-12-22-garuby-jit-teams/handoff/rev-io2/break/t/`）: `DATA`（q4 `data_const`）、`ARGF` の object と `-i`（q6 `argf_const`・q3 `argf_inplace`）、`$<`、`-ne` と `-`（標準入力の program、q5 `stdin_child`・`stdin_script`）。
- [ ] `[P2][M]` 要旨: 変数の寿命（design.md 6.6）の費用を減らす（lead 2026-12-25、io-2 の merge の後）。機械語で、GC の対象にならないと guard で分かっている値（Integer の即値・true / false / nil・Symbol・箱に入れていない Float）を、名前のある値の扱いから外し、register を次の値に貸す。guard の後なので、利用者の class の `-` の結果と区別できる（インタプリタで型から外す案を却下した理由はここには当たらない）。難しい所: frame の形はインタプリタと共有で、nil で埋める 1 語は残る。いまの費用（`--jit`、enc1 との差）: 命令数 fib +2.49 %・tak +2.27 %・Optcarrot +1.89 %・binary_trees +0.62 %・mandelbrot +0.52 %・gcd +0.40 %、ほかは +0.28 % 以内。時間は sp4 で fib +5.9 %（作り直す前の版）。数字は `~/ruby/src/trials/2026-12-25-garuby-local-lifetime/`。
- [ ] `[P3][S]` 要旨: `ENV.dup`・`ENV.clone` が Object の写しを返す（actual `#<Object:0x…>`、`p ENV.clone` は SystemStackError / expected TypeError「Cannot dup ENV, use ENV.to_h …」）。t/hand の `kfail49_1210` がそこで止まる（io-2、2026-12-25）。
- [ ] `[P2][S]` 要旨: 小さい違い（rails-1d の残り）。`File.singleton_methods` と `IO.singleton_methods` の差（t48_audit_1220 の `fsm_io`）、`Fiber#blocking?`、`Random::Base`（`Random.superclass` が `Random::Base` でない。random.rs）、`File.new(...) { }` の warning。
- [ ] **コードの中の名前を OBASSAN に合わせる**（user 2026-12-25 に決定。BASSAN = Block-Argument Static Single Assignment Notation、OBASSAN = Ordered Bytecode Allocated from Static Single Assignment Notation。文書は直した）: `code.rs` の module の説明、`vm.rs` のインタプリタの呼び名（OBVM = OBASSAN Virtual Machine）、`--help` と `--dump-code` の文面、docs/eval.md の古い記述（「レジスタは SSA の値の番号そのもの」は 2026-12-10 までの形）。待っている束が master に入った後に 1 回で

- [ ] `[P1][M]` 要旨: rails 束 2、encoding の残り（enc-1 の後）。byte 単位の `read(n)` と `unpack`、UTF-16LE / BE、`encode(xml: :attr)`、`Random.urandom` の長さ。確かめ: tzinfo の全時間帯が読める。
- [ ] `[P3][S]` 要旨: C 拡張の層を入れた merge（2639bdc）で、拡張を使わない Optcarrot の命令数が +0.058 %（`--jit` +0.050 %）。原因を見る（cext-1 12-25、trials 2026-12-22-garuby-jit-teams の gates/cext-1-4-counts.txt）
- [ ] `[P3][S]` 要旨: C の API の小さい違い（cext-1 12-24、二つ目の review。一覧は `cext/test/known-diff.txt` の adv*・rep2）: `rb_block_proc` が毎回別の Proc（actual `equal?` false・expected true）、`rb_iter_break` で外の block の loop を抜ける（actual LocalJumpError・expected 42）、`rb_integer_pack` の nails、`rb_cstr_to_inum` の負の基数、RangeError などの文、`rb_obj_clone` が利用者の `clone` を呼ぶ
- [ ] `[P3][S]` 要旨: 名前の無い class の singleton class の `inspect` が actual `#<Class:>`・expected `#<Class:#<Class:0x…>>`（cext-1 12-24）
- [ ] `[P3][S]` 要旨: backtrace に `Proc#call` の frame が出る（actual `'Proc#call'` の行がある・expected 無い。cext-1 12-24、`rb_funcall(proc, "call")`）
- [ ] `[P3][S]` 要旨: 名前解決（`getaddrinfo`・`getnameinfo`）の間は、signal の handler も Thread も止まる（sock-1 12-25、docs/cext.md 10.3）。拡張は `rb_thread_call_without_gvl2(wait_getaddrinfo, arg, cancel_getaddrinfo, arg)` で条件変数を待つので、signal が来たら `ubf` を呼べばよい。案: `ubf` を持つ呼び出しの間だけ、signal を見て `ubf` を呼ぶ thread を置く。IP address の文字列と `/etc/hosts` の名前では困らない
- [ ] `[P3][S]` 要旨: `Process.setrlimit` / `getrlimit` と `spawn` の `rlimit_*:` が無い（sock-1 の review 12-25。actual NoMethodError / NotImplementedError、expected 動く）。`setrlimit(2)` の口は `io_fd.rs` に 1 つ足すことになる
- [ ] `[P3][S]` 要旨: Ruby で書いた組み込みが、別の組み込みを名前で呼ぶ（sock-1 12-25、`cext/test/review/own.rb`）。利用者が `Time#localtime`・`Encoding.find`・`Struct.members`・`Kernel#Rational` を上書きすると、`Time#getlocal`・`Integer#chr`・`Struct.new` の instance・`Time.at` がそれを呼ぶ（actual 呼ぶ、expected 呼ばない）
- [ ] `[P3][S]` 要旨: `Marshal` が入ったら（sock-1・thr-1 12-25）: `known-diff.txt` の `addr ai_marshal` を消して `cext/test/stage3b/` を流し、CRuby の `test/socket` の Marshal 4 件（`test_marshal`・`_inet6`・`_unix`・`test_udp_server`）を `tools/upstream/mini_unit.rb` で通す。`objspace` の 1 件（`test_read_buffer_is_shrunk`）は別。
- [ ] `[P3][S]` 要旨: 捕まえられなかった例外の報告が `to_s` / `message` の上書きを見ない（cext-3 12-25）: `class E < StandardError; def to_s = "T"; end; raise E, "x"` の標準エラーが actual `x (E)`・expected `T (E)`。`Vm::uncaught` が記録の文を直に読む
- [ ] `[P3][S]` 要旨: `require "io/console"` の後の `StringIO.new("x").getch` / `getpass` が actual NoMethodError・expected `"x"`（cext-3 12-25）。CRuby の StringIO は、定数の名前でない module `IO::generic_readable` を include する
- [ ] `[P3][S]` 要旨: io.rb が読まれるまで `IO.method_defined?(:getc)` が actual false・expected true、`IO.instance_methods(false)` が actual `[]`（cext-3 12-25、6b0620f の後の木で確認。`$stdin.respond_to?(:getc)` は true で、それを呼ぶと io.rb が読まれて以後は true）
- [ ] `[P3][S]` 要旨: rails-1c の残り（2026-12-24）。`Module#set_temporary_name`・`Module#descendants`・`undefined_instance_methods` が無い、特異クラスを入れた定数で `name` が nil（expected: 定数の名前）、`raise Er, k: 1`（cause 以外のキーワード）が NotImplementedError、`full_message` が無名の例外クラスの名前を出す（expected: 出さない）、`Struct.new(:a)` の accessor で `method_added` を呼ばない、`Module.constants`（引数なし）が利用者の定数を含まない。ほかは docs/autoload.md 7 章・docs/ruby2_keywords.md 1 章。
- [ ] `[P2][S]` 要旨: path-1（Pathname・Ractor・GC.stat・ObjectSpace.each_object を入れた後の残り、2026-12-25）。(1) `GC.disable` / `enable` / `stress` / `compact` / `config` / `latest_gc_info` / `measure_total_time` / `total_time`: 実際に止めるには heap の flag（due_slow）が要り GC の中核に触る。railsbench は呼ばない（当て木の `GC.disable = false` の 1 行を外しても shimgate が 5,663 行一致、2026-12-25）。ほかのプログラムが呼ぶと NoMethodError。(2) `ObjectSpace.each_object(X)` は Class・Module・特異クラスの instance だけ（ほかは NotImplementedError。heap を歩く手段が無い）、`count_objects` は無い。(3) `GC.stat` の key は `count`・`major_gc_count`・`minor_gc_count`・`total_allocated_bytes`・`heap_live_bytes` だけ（`total_allocated_objects` など CRuby の key は、値が無いので無い。ActiveSupport は `key?(:total_allocated_objects)` で見るので無くてよい）。(4) `Ractor.new`・`send`・`receive`・`Port` は無い（`Ractor.new` は NotImplementedError）。`Ractor.make_shareable(copy: true)` は Marshal が無いので NotImplementedError。(5) 範囲 literal `"a".."b"` が `Ractor.shareable?` で false（expected true、t/hand `garuby_ractor_shareable_range_1225`）。(6) `File.expand_path` の BINARY の path と UTF-8 で非 ASCII の `~` / dir（expected Encoding::CompatibilityError、t/hand `garuby_expand_path_binary_home_1225`）。(7) 初めて参照するときに作る定数（`Pathname`・`Ractor`・`Math`・`ObjectSpace` ほか）が `Object.constants` に無く、`remove_const` した後に `defined?` が「constant」のまま / 参照前の `remove_const` が NameError（CRuby は nil / 削除できる。vm.rs の `lazy_pending` の形そのものの限界）。(8) `Process::Sys`・`Process::UID`・`Process::GID` が無い（Rails は使わない）。(9) `TracePoint`・`Marshal` が無い（束 7）。
- [ ] `[P2][M]` 要旨: Thread の残り（thr-1 2026-12-25、docs/threads.md）。名前解決の間の Thread、`require` の途中を別の Thread が待つ形（boot-1）も見る。`rb_thread_call_without_gvl` の間は全 Thread が止まる（blop の `Cfunc` に載せる。中で `rb_thread_call_with_gvl` を呼ぶものがある）。別々の Queue で 1,000 本待つと push + pop が 9,468 命令（CRuby 952。待ち手を相手ごとの列に）。GC・finalizer の stress と `Thread#raise` の組は見ていない。
- [ ] `[P2][M]` 要旨: lock の速さ（lead 2026-12-25、Rails が 1 リクエストで何度も使う）。空いた Mutex の `lock` + `unlock` 998 命令（CRuby 473）、`synchronize` 1,145（951）、`Monitor#synchronize` 1,680（914）、`Thread.current` 681（232）、`thread_variable_get` 1,983（411、Ruby で書いてある）。測り方は trials `2026-12-25-garuby-threads/mx.rb`。
- [ ] `[P3][S]` 要旨: 入れ子の Timeout の期限が同時に過ぎると、内側の Timeout だけが届いて外側が失われることがある（thr-1 の review）。CRuby も正しくない。最初の Timeout は、Thread の部分の読み込みの分だけ遅れる。
- [ ] `[P3][S]` 要旨: Thread の review で残した違い: 2 本の Thread が同じ IO を同時に `close` すると、後の方が先の終わりを待たずに返る（再現は trials `2026-12-22-garuby-jit-teams/handoff/rev-thr-a/t/close_ways.rb` の `two`）、`rb_thread_call_without_gvl` の中の `read` が、待つ前に来た signal で起きない（`ubf` を呼ばないため。同 `c_sig.rb` の `early`）、例外で終わるときの finalizer と表示の順、`undefine_finalizer` が finalizer の数に比例すること。
- [ ] `[P3][M]` 要旨: 大きい整数のべき乗が遅い（`7 ** 3_000_000` が 6b0620f の build で約 20 秒、開発機で 1 回。CRuby の時間は測っていない）。
- [ ] `[P2][S]` 要旨: Fiber を作っては捨てる program が、malloc の境目に当たると 4 倍ほど遅い（thr-1 2026-12-25、threadfuzz の seed 12298）。Fiber ごとの register の領域（`Ctx::with_stacks` の `Vec::with_capacity`）が glibc の arena の heap の端に当たり、作るたびに mmap、捨てるたびに munmap になる（page fault が 1 本に 1 回、kernel の命令が user の 3 倍）。native stack と同じく、捨てた領域を何本か取っておく。
- [ ] `[P3][L]` 要旨: Fiber scheduler（`Fiber.set_scheduler`・`Fiber.schedule`・`Fiber#blocking?`）が無い。作らなくてよい（lead 2026-12-25）。ruby/spec の core/fiber・mutex・queue の残りの失敗の多くはこれ。
- [ ] `[P3][S]` 要旨: Thread の小さい違い（thr-1 2026-12-25、CRuby の test_thread.rb）。`Thread.new(&Module.method(:nesting)).value` が actual `[Method]`・expected `[]`。`Thread#name=` は native の名前を変えない・`native_thread_id` は全部 process の番号（1 本の native thread なので）。Thread の block から、作った method の `yield` で外の block が `break` する形（`to_enum(:foo).first`）が actual nil・expected 42。`Thread#keys` の順。再帰する `hash` を短絡しない（`test_recursive_outer`、Thread と関係ない）。
- [ ] `[P3][S]` 要旨: `KeyError.new(msg, receiver:, key:)`・`FrozenError.new(msg, receiver:)`・`KeyError#key` が無い（actual ArgumentError / NoMethodError。`Thread#fetch` の `e.key` で見つけた、thr-1 2026-12-25）。
- [ ] `[P1][L]` 要旨: rails 束 7、つなぐ。手を加えない railsbench は、待っている束を合わせた試しの木で通った（12-25、当て木は stackprof の骨組みだけ、102 route 一致）。残り: thr1・sock1・boot2 の merge の後に master そのもので 1 回、sp4 で時間、stackprof（足りない C API 13 個）、fiddle。
- [ ] `[P2][S]` 要旨: `tools/gate.sh` に shimgate の段（当て木つき railsbench、9〜15 秒）を path の引数で足す（docs/rails-plan.md「関門の段の候補」）。
- [ ] `[P2][S]` 要旨: ruby-bench で見つけた小さい違い（12-26 確認）。`:a.name.equal?(:a.name)` #=> `false` (expected: `true`)（symbol-name-ractor）。`Module#set_temporary_name` が無い（sequel）。
- [ ] `[P1][L]` 要旨: インライン化（O6、docs/jit-inline.md、docs/jit-opt.md 4.5）の残り。小さいメソッド（段 1〜3）・`yield`（段 4）・`times` / `each` / `map`（段 5）は済み（同 7〜9 章）。残り: (1) 複製した本体の中に残る call（定数・`Integer#>>`・省略可能な引数・`Class#new`・`send(:sym)`、`render_pixel` は 55 op で Optcarrot の call の 16 %）。再帰は対象外。(2) block を呼ぶ builtin の `step`・`upto`・`each_with_index`・`Range#each`（Optcarrot の `main_loop` は `0.step(248, 8)` で、block が 86・108 op と大きく call が残るので、(1) が要る）。(3) prelude の `inject`・`map`（Range）: block の中の `yield` が call のまま残る（blocks の残りの大半、1 回約 260 命令）。(4) `begin` の中の send、`&b`、Array を分配する block。builtin が呼ぶ block で `BlockCall` を使うのは引数 1 個の 5 つだけ（旧 L40・L56 (1)・L57 (1)(2)）。
- [ ] `[P1][M]` 要旨: alloc_small の残り、String の操作の機械語の側（str-1 の束 2）。本体は済み（`--jit` 9.146G → 4.066G 命令、ZJIT 6.13G。時間は未計測）。残りは helper と send の経路: 1 回あたり `+` 379・`dup` 322・式展開 679（`to_s` と `concat_strings` が `other_op` を通る）・`bytesize` / `empty?` / `to_s` 208〜223（YJIT 5〜9）・`==` 273。案: `DIRECT_*` に `to_s`・`concat_strings`・String の `+` を足す、`size` / `bytesize` / `empty?` / `<<`（余裕があるとき）を機械語に。ASCII の印を header の flags に持てば長い String の `size`・`[]` が毎回数えずに済む（変更は `Heap` の数か所に集まっている）。束 1 で増えたもの: `size` 82 → 95（`char_len` の ASCII でない場合を別の関数に出す）、`s << 65` 978 → 1,028。JIT の中核に触るので int-1 と順番を合わせる。
- [ ] `[P1][M]` 要旨: Optcarrot の monoruby との差の残り（内訳: `~/ruby/src/trials/2026-12-24-garuby-optcarrot-gap/README.md`。①〜⑤ は済み、定常 1 フレーム 49.0M → 約 37.9M 命令、monoruby 16.6M、⑥ shape の検査の使い回しと ⑦ `render_pixel` の inline 化も済み、約 30.8M）。残り: ⑧ ivar の型、⑨ Symbol の send を site の小さい表で、⑩ block つき `step` / `each` の inline 化。
- [ ] `[P2][M]` 要旨: 同じ object の検査と読みの使い回しの残り（docs/jit-opt.md 12。shape の検査は済み）。(1) 変数を足す set（`AddIvar`）を exit する形にして、`initialize` の `@a = …; @b = …` の検査を 1 回にする（binary_trees・alloc_small）。(2) Array の class の検査（Optcarrot 1 フレーム 316K 回）: ivar から読むたびに別の値になるので、ivar の読みを前の読み・書きの値で済ませる（register の寿命が要る）のが先。(3) native call の後の検査（callee が shape を変えないと分かる場合）。(4) `cmp dword [m], imm`、cold な呼び出しをまたぐ値の slot との出し入れ（旧 L33）。

## JIT

### 最適化器

- [ ] `[P1][M]` 要旨: Float を箱に入れない段の残り（O3、docs/jit-opt.md 9 章）。(1) 全レジスタを保存する cold な call を jissan に足す（いまは cold block の call でも、またいで生きる値の range が全部切られる。これができたら float の結果も後で box にする）。(2) Fixnum との混合の `==` / `!=`・`%`・|n| > 2^53。(3) `int_to_float` の共通化と loop の外への移動。(4) `float_* or interp` の slow path だけで語を作る（旧 L31）。
- [ ] `[P2][M]` 要旨: 残りの束（docs/jit-opt.md 5 章の表）。O2 = lowering 側に残る検査、O8 = native frame の nil 埋めをやめる、O4 = 効果のある loop の外へ型 guard を出す、O9 = レジスタ割り当て、O10 = escape analysis（O5・O6 の後）。見込みは推定: O2 は fib −5 %・tak −3 %、O8 は fib −5 %・tak −6.5 %（旧 L41）。
- [ ] `[P2][S]` 要旨: O1 の残り（docs/jit-opt.md 7 章）: class と shape の事実、比較からの型。機械語への入口はどれも KASSAN の辺にする（pass は辺の無い入口を知らない）（旧 L42）。
- [ ] `[P2][S]` 要旨: 熱い builtin を命令にする（O7）。stats で熱いものから。known send を含む loop は guard を前に出さない。`Float#==` の flonum でない Float、`Integer#to_f` の 2^53 超、`Float#to_i` の Fixnum 超はインタプリタの send のまま（旧 L32 (2)(3)）。
- [ ] `[P2][S]` 要旨: loop の外に出せない guard（build.rs の `hoist`）: `Interp` か `FloatOrInterp` を 1 つでも含む loop、if の合流を通る header parameter、branch の腕から直接入る header、block 0 が header の loop（旧 L54 (2)・L66 (3)）。
- [ ] `[P3][S]` 要旨: Float の profile。一度 -0.0 や 1e300 を見た site はずっと `FloatOrInterp`。`LEARN_OPS`（65,536）としきい値は未調整。exit stress では型つきの形を通る回数が減る（旧 L66 (4)〜(6)）。

### 呼び出し・yield・builtin

- [ ] `[P2][M]` 要旨: polymorphic な `yield`。site が期待する block は 1 つで、違う block は helper（約 150 命令）、lambda・`&:sym`・splat つきはインタプリタの op。共有の iterator を Ruby で書く案（測って見送った、docs/jit.md 5.13）はこれと、再定義の影響を受けない loop 用の op が前提（旧 L57 (1)・L62 (3)）。
- [ ] `[P2][M]` 要旨: builtin の send は 1 回約 355 命令（`Math.sqrt` を命令にする前の計測）。オペランドを即値で渡し、機械語が引数を callee の frame に書く（旧 L56 (2)）。
- [ ] `[P2][S]` 要旨: `when "literal"` は String を毎回作る（1 回約 200 命令、oc-5 2026-12-24）。凍結した String なので、GC の root になる表に 1 つ置いて読めばよい（`Jit::const_vals` と同じ形）。`when 1..3` の Range も同じ。
- [ ] `[P3][S]` 要旨: in line の `[]`・`[]=`・`<<`・`size` の再定義の検査（読みと比較で 2〜3 命令、Optcarrot で 1 フレーム約 1M）を patch point に。op ごとに snapshot が要り、効果のある op の後ごとに patch point も要る（docs/jit-opt.md 11「Not done」）。
- [ ] `[P2][M]` 要旨: native call の上限と粗さ（docs/jit.md 5.6）。cell は 1024 個で、尽きた send は `Interp` のまま。無効化はメソッド名単位で class を見ない。`Try` の中の send は `Interp`。7 語を超える native frame は thunk 経由。例外と `ensure` を安くするのは、`rescue` を多用するベンチが入ってから（旧 L55 (3)・L69）。
- [ ] `[P2][M]` 要旨: 1-store frame の残り（docs/jit.md 5.7）。記録を全部書く形への切り替えが回数だけで決まり、比率を見ず戻らない。call site ごとに caller を作り直す。frame の記録 1 つ約 35 命令を、記述子の雛形の copy にする（旧 L70）。
- [ ] `[P2][M]` 要旨: OSR の残り（docs/jit.md 5.11）。loop を抜けた後はインタプリタのまま。呼び先に機械語ができるたびに作り直す（回数は測っていない）。irreducible な loop は対象外（旧 L61）。
- [ ] `[P2][S]` 要旨: test の mutation で捕まらず、誤りになり得るもの。`jit_const` の `COMPACT` の検査、`block_yield` の `enter` op の比較（code GC を入れるときに要る）、大きい frame のレジスタ 8〜15 の nil 埋め、`BlockCall` の `jit_limit`。衝突させるテストを書く（旧 L56 (6)・L57 (5)）。
- [ ] `[P3][S]` 要旨: 機械語への入口は 1 回約 116 命令（`enter_jit` 約 60）。Optcarrot の約 0.5 % なので後（旧 L54 (1)・L55 (4)）。
- [ ] `[P3][S]` 要旨: `Class#new` の予測の死んだコードを消す: `Vm::jit_new_class` の後半と、それだけを守る `jit_new_site` の `class_of` の検査（jit/alloc.rs）。消したら docs/jit.md 5.15 の表と mutation の節を直す（旧 L37）。
- [ ] `[P3][S]` 要旨: in line の割り当ての残り（docs/jit.md 5.15）: Range・Hash の literal と式展開、引数の数が単純でない `initialize`、17 slot 以上の object、Struct・例外（旧 L38）。

### jissan・コード生成

- [ ] `[P2][M]` 要旨: 大きい関数のコンパイルが 2 乗。jissan の `assemble`・`reg_at`・`verify` のため、BASSAN で 10,000 命令を超える関数は対象外にしている（`jit::MAX_INSTS`）。3,500 個の Float の op の関数で 1 回約 0.13 秒（旧 L66 (8)・L67 (9)）。
- [ ] `[P2][M]` 要旨: jissan の allocator。値の range を 1 本の区間で持ち穴を使わない。足りないと segment 全体をメモリに置く。slot を使い回さない（旧 L53 (1)(2)(11)）。
- [ ] `[P3][M]` 要旨: jissan に無いもの: `[base + index * scale]`、helper の float の引数と戻り値、メモリとの `cmp` / `test` の 1 命令化、短い encoding（旧 L53 (3)・L54 (6)）。
- [ ] `[P3][M]` 要旨: 捨てた本体の機械語を解放しない（code GC）。文字列の eval の漏れ（下の「インタプリタ」）と一緒に考える（旧 L54 (4)）。
- [ ] `[P3][S]` 要旨: Linux x86-64 以外で build できない。JIT を `cfg` で外す形が無い（旧 L67 (4)）。
- [ ] `[P3][S]` 要旨: helper の中の panic は abort になり、`BufWriter` の出力が失われる。直すなら stdout を flush する panic hook（旧 L52）。
- [ ] `[P3][S]` 要旨: 写しの保守。`jit/rt.rs` の `jit_step` と `jit_*` は `run` の case と同じ処理を 2 か所に書いている。`run` を変えたらここも変える（旧 L55 (5)・L67 (2)）。

## インタプリタ

- [ ] **呼び出しの重い形を軽くする（束 call-1 の残り、opus 1 本）**: 53 種の操作の命令数を CRuby・YJIT と並べた表（trials/2026-12-25-garuby-callkinds、826f879 と、その下の `after-call1.tsv`。loop の分を含む、garuby / `--jit` / CRuby / YJIT）。負けの大きいもの:
  - `super`（docs/super.md の表の後、引数 1 つで 941 / 668 / 798 / 377）: 機械語から直接は呼ばない。`Callee` に「self の class」の guard と `Holder` の印の付いた frame が要る。refinement が 1 つでもあると表を使わない（要る例は見つかっていない）
  - Hash の残り（docs/hash.md。`h.merge(j)` 6,016 命令、CRuby 1,844。`Thread.current[:x]` 1,257、CRuby 686）: `merge` を Rust に、`Thread#[]` は `Thread.current` と 2 回の send
  - `Thread.current[:x]` が Fiber ごとでない（前から。actual: 別の Fiber からも同じ値、expected: nil）。review の h_edge
  - `Hash#values_at` は 4,422 命令（CRuby 754）、要素 1 つの `update` は 3,138（CRuby 1,000）。review の計測、12-25
  - `Hash#initialize_copy` を直に呼んでも中身が替わらない（前から。CRuby では `replace` と同じ。`{a: 1}.__send__(:initialize_copy, {b: 2})` は actual `{a: 1}`、expected `{b: 2}`）
  - 利用者の `hash` が組み込みの値の `hash` を返しても、その値と同じ鍵にならない（前から。`class W; def hash = "a".hash; def eql?(o) = o == "a"; end; {"a" => 1}[W.new]` は actual nil、expected 1）。組み込みの種類は `key_hash` をそのまま、利用者のは返した数を混ぜて使うため
  - `Hash#assoc`・`Array#assoc` が、同じ object を `==` で比べる（前から。`n = Float::NAN; {n => 1}.assoc(n)` は actual nil、expected `[NaN, 1]`。boot-1、12-25）
  - Array・Hash のサブクラスが上書きした `hash` / `eql?` を、鍵にしたときに呼ばない（前から。`class A < Array; def hash = 1; def eql?(o) = true; end; {A[1] => 1}[A[2]]` は actual nil、expected 1）。`super` で組み込みに戻る道（`key_hash_as::<OWN>` の `eql?` 版）が要る
  - block literal を渡す、省略できる引数やキーワードのある method は、機械語から native に呼ばない（`bind_site` は block の無い呼び出しだけ）。`**rest` のある method も
  - 引き渡しの残り（docs/keywords.md 6。`f(...)` に位置引数 1 つで約 2,160 命令、CRuby 約 1,000。キーワード 1 つも渡すと 2,641 と 1,249）: `*rest` の Array。`*r, **o, &b` にキーワードを渡す形（約 8,480 と 3,330）は Hash の写し
  - 条件は docs/current_goals.md「特定のベンチマークだけに合わせた調整はしない」。前後の表と、別に書かれたプログラムでの効きを出す
- [ ] `[P2][M]` 要旨: `tools/jitfuzz/odd_args.sh`（組み込みの全 method に変な値を渡して CRuby と比べる、12-25）で残る違い。panic は 1,002 method で 0。`(1..).to_set { 1 }` が終わらない（expected RangeError）。値の違いは Hash・Set・Array が 4,024 行、ほかの 17 種が 11,879 行（String 4,980・Enumerable 1,053・Kernel 1,025 が多い）で、1 行ずつは見ていない。表は trials 2026-12-25-garuby-odd-args。多いのは変換の失敗の文面と、途中で変えた後の中身。`--jit` と GC stress でも 1 回流す
- [ ] `[P1][S]` 要旨: CRuby master にあって garuby に無い method（`odd_args` で見つかった、12-25）。4.0.10 にもある **`Array#filter!`**・`Range#overlap?`・`Range#bsearch`・`Symbol#intern`・`Object#public_method` は小さく、すぐ足せる。master で入った新しいもの: `Range#clamp`・`Integer#bit_count`、`String#bit_*`（8 つ）・`bitwise_*`（8 つ）、`Proc#source_range`・`syntax_tree`
- [ ] `[P2][M]` 要旨: 組み込みに変な値を渡したときの違い、多い順に 20 種類（`odd_args` 12-25、行数は i17 の素の実行。全部の表は trials 2026-12-25-garuby-odd-args の `kinds-*.md`。actual / expected）
  - `Hash#==`・`eql?`・`Array#==`: 相手が `to_hash` / `to_ary` に応える object でも false / 相手の `==` を尋ねる（約 210 行）
  - 変換の失敗の文面: 「no implicit conversion of X into Integer」/「can't convert X into Integer (X#to_int gives nil)」（287 + 245 行。`Array#max`・`min`・`pop`・`shift`・`String#sum`）。逆向き（185 + 200 行。`Array#[]`・`slice`・`String#[]`: `to_int` が String や Array を返すとき「no implicit conversion of String into Integer」）
  - `hash` が nil を返す鍵: 「no implicit conversion from nil to integer」/「no implicit conversion of nil into Integer」（92 行）、NaN を返す鍵: TypeError / FloatDomainError（92 行）
  - 「#<X> is not a symbol nor a string」/「can't convert X into String (X#to_str gives 1)」（86 + 288 行。`inject`・`define_singleton_method`・`instance_variable_defined?`）
  - 「(X#to_str gives TrueClass)」/「gives true」（126 行、15 method）
  - 引数を受け取れない: `Hash#any?(pattern)`・`Array#each_entry`・`each_with_index`・`reverse_each` に引数・`Hash#transform_keys(hash)`（323 + 361 行。`transform_keys` の Hash の形は普通に使う）
  - `String#strip`・`lstrip`・`rstrip` の文字の指定: NotImplementedError（786 行）。`String#tr(hash)`（226 行）
  - `Set#disjoint?`・`intersect?` に Set でないもの: NoMethodError / ArgumentError「value must be enumerable」（148 行）。`Set#to_set` に引数: ArgumentError にならない
  - `Array#insert`・`Hash#assoc`: 変換できない引数で例外が出ない（127 行）
  - `default_proc=` の文面（70 行）、`Array#join`・`*` の「can't convert to String」（59 行）、`Symbol#upcase` などの「invalid option」（244 行）、`Integer#allbits?` などの「can't be coerced」（180 行）
  - `Array#pop`・`shift`・`max`・`min` で変換の途中に受け手を変える形（86 行）
- [ ] `[P2][S]` 要旨: `eval("using M", binding)` の後、その file に書いた `def` と式に refinement が黙って効かない（load-1 の review 12-25、7df177e でも同じ）。`module M; refine(Integer) { def rq = :rq }; end; eval("using M", binding); def f = 1.rq; f` が actual NoMethodError・expected `:rq`。docs/refinements.md 2 の「黙って効かない、にはしない」と合わない（NotImplementedError にするか、効かせる）。
- [ ] `[P3][S]` 要旨: load-1 の review（12-25）で見つかった前からの違い。(a) `alias_method` した method を持つ module の `import_methods` は expected ArgumentError「Can't import method which is not defined with Ruby code: Mx#b」・actual 通る。(b) 同じ文字列の `eval "END { .. }"` を 2 回すると expected 2 回走る・actual 1 回（eval の cache）。(c) `define_method(:mm, Mo.instance_method(:mm))` した method の frame の label は expected `Mo#mm`・actual `K#mm`。
- [ ] `[P3][S]` 要旨: 要素を探す method が `==`・`eql?`・`hash` を聞く回数と相手が、CRuby と違うもの（load-1 12-25、前から。`index`・`rindex`・`include?`・`Array#==` ほかは同じ: tests/rb `array_eq_asked_1225`）。`find_index` は同じ object にも `==` を聞く（expected 聞かずに見つかる）、`Array#|` は `eql?` を聞かない、`uniq` の `hash` の回数、`Hash#value?`・`key`・`rassoc`・`Array#assoc`・`Array#<=>` の一部。
- [ ] `[P3][M]` 要旨: 読み込みの残り（load-1 12-25、docs/lazy-compile.md）。(a) 約 2,900 個を超える値が同時に生きる Hash の literal は、割り当て器が 400 万組まで数えてあきらめる（`dup_array` のような形が無い）。(b) `--jit` でないときも BASSAN（Rails の環境で 29 MB）を持っている。使うのは `import_methods` の写しだけ。(c) prism の側の約 1/3 は serialize（activerecord と mail で約 1/3）。(d) 整数が何千も並ぶ配列は、1 個ずつ AST の node になる（mail の残り 959 M の 3 割）
- [ ] `[P3][S]` 要旨: 初めて使うときに読む組み込みの表（docs/lazy-core.md）に、Rational・Complex・encoding の stub と File・Dir・Time・IO・Encoding・ENV の `method_missing` を移す。stub は alias すると stub の写しになり、`respond_to?` は file を読む。 IO・File では、それが最初の操作だと誤る（6b0620f から、12-25）: `class IO; alias old_read read; end`・`File.instance_method(:size)` は actual NameError、expected ある。`IO.public_method_defined?(:read)` は actual false、expected true。`$stdout.method(:puts).owner` は actual Kernel、expected IO。`Kernel.respond_to?(:spawn)` は actual false、expected true。
- [ ] `[P3][S]` 要旨: Ruby で書いた組み込みの中で上がる変換の TypeError が `<internal:…>` の行と補助の method を指す（call-1 の review 12-25、c682bec から）。`[1].each_slice("a") { }` の backtrace の先頭が actual `<internal:prelude>:299:in 'Kernel#__conv'`、expected `x.rb:1:in 'Enumerable#each_slice'`。引数の数の誤りは `Vm::leave_unentered` が呼ぶ側の行に直している。同じことを `fill_backtrace`（先頭から続く内部の frame を 1 つにまとめる）でできるか見る。
- [ ] `[P3][S]` 要旨: 組み込みの引数の形が CRuby と違う 13 個（`ruby tools/core_shapes.rb <garuby> --all`、12-25）。引数を取れないもの（実際の呼び出しも ArgumentError になりうる）: `Symbol#{upcase,downcase,capitalize,swapcase}`・`Enumerable#{each_entry,entries,reverse_each}`・`Hash#transform_keys` は actual `[]`・0、expected `[[:rest]]`・-1。余分に取るもの: `{Range,Enumerable,Set}#to_set` は actual `[[:rest]]`・-1、expected `[]`・0。名前だけ: `Integer#ceildiv`・`Array#fetch_values`。表に無い組み込みも合わせると 950 個のうち 32 個。
- [ ] `[P2][S]` 要旨: `Array#flatten` が `method_missing` で答える `to_ary` を聞かない（c682bec から、12-25）。`class Q; def respond_to_missing?(m, a) = m == :to_ary; def method_missing(m, *) = m == :to_ary ? [7, 8] : super; end; p [Q.new].flatten.size` は actual 1、expected 2。array.rs の `has_to_ary`（`to_ary_defined` と `lookup` だけを見る）。`Array#join` の `to_str`・`to_ary` も同じ形の探し方なので一緒に確かめる。
- [ ] `[P2][S]` 要旨: `Proc` のサブクラスが効かない（前から、12-25）。`class SP < Proc; def call(*a) = [:sp, super]; end; s = SP.new { |x| x }; p s.class, s.call(1)` は actual `Proc`・`1`、expected `SP`・`[:sp, 1]`。
- [ ] `[P2][M]` 要旨: call-1 の review（12-25）で見つかった前からの違い。再現は trials `2026-12-22-garuby-jit-teams/handoff/rev-call/break/repro/`（CRuby と並べて流す）。
  - `N.prepend(M)` を、N が include された後でする（r7）: 後から足した module が 2 か所目に入らない
  - `prepend` した class の `remove_method` で無い method を消すときの message（r10。actual `method 'm' not defined in F`、expected `... in #<F:0x…>`。CRuby が内部の class を見せている）
  - 組み込みの literal の比較（`[q].include?(3)`）の backtrace に `Array#include?` の行が余分に出る（r11。CRuby は `opt_newarray_send`）
  - 無名 module の method の backtrace の label（r12。actual `#m`）、文字列でない `inspect` の `p`（r12）、`Integer#eql?` の持ち主
  - refinement を後から足した class の `instance_variables` など、`define` と `prepend` の順（r9）
  - block の既定値の中の外側の変数（`l = :outer; proc { |n: [l], l:| }` の n。r2。actual [:outer] 系 / expected 渡された l）
  - `def m(a, )`（master の新しい文法。r4。同梱の prism が古い）
- [ ] **ソースの読み込みを軽くする**: 呼ばない 1,400 method（9,800 行）を読むのに garuby 288 M 命令・CRuby 98 M（trials/2026-12-25-garuby-callkinds）。Rails は 1,804 file・34.9 万行を読む。案: method と block の本体の compile（AST → BASSAN → lower → allocate）を、初めて呼ばれるときまで延ばす。構文の誤りは prism が先に出すので変わらない。確かめること: AST を持ち続けるメモリ（または source から読み直す）、compile の時に出す警告の順番、`--dump`、GC の root、機械語の compile との関係

- [ ] `[P2][L]` 要旨: binary_trees と alloc_small が CRuby のインタプリタより遅い（sp4: 0.377 対 0.262 秒、0.554 対 0.502）。`Class#new` が主で、`N.new(1, 2)` 1 回が約 1,170 命令（確認 12-24、開発機、1 回。2026-12-22 は 2,167、CRuby は当時 806）。builtin の `new` から `initialize` を `send_kw` で呼び直している。案: `initialize` の inline cache を site に持つ（旧 L196・L411）。
- [ ] `[P2][S]` 要旨: `code::allocate` に長い eval で時間がかかる。20 万行の本体で時間の 90 % 超（perf）。`cstack_overflow_1206.rb` は 7.1 秒（確認 12-24、CRuby 0.3 秒）で、`make test` の 15 秒の上限に負荷しだいで掛かる。2 乗になっていないかを見る（旧 L43・L515）。関数の置き場所だけでも cycles が約 20 % 動く（str-1 12-24: 命令数 71.9G と機械語は同じ、先頭の番地 mod 64 が 0x30 → 0x10 で 1.93e10 → 2.35e10、3 回とも）。`GARUBY_NO_OPT=1`（108.0G 命令、11〜12 秒）は関門で上限を越えた。
- [ ] `[P2][M]` 要旨: 起動の命令数（`1` だけの program で 6.0 M、load-1 12-25。前は 17.7 M）。prelude.rb（13.5 KB）を毎回 parse・compile する。案: build 時にコンパイルして埋め込む（docs/require.md）、それまでは Rust で書くか ext.rb / late.rb に置く。ext.rb に移せなかったものと理由は旧 L458（旧 L117・L123・L147・L427）。
- [ ] `[P2][M]` 要旨: ホットな経路の費用（2026-12-10 の profile。その後のコードでは取り直していない）: `send_op` の prologue、`return` と `reload!` 1 回約 40 命令、`enter_block` 約 170、ivar の hit 約 33、1 命令の重さ（YARV の約 1.4 倍）、レジスタの境界検査、演算子ごとの再定義の検査。JIT を優先し、起こす前に profile を取り直す。候補と採らなかった案は旧 L206〜L217・L464〜L490 と trials `2026-12-10-garuby-*` にある。
- [ ] `[P2][S]` 要旨: 上限（main 16,777,216・Fiber 2,097,152 レジスタ）より多い要素の splat が SystemStackError（確認 12-24、1,700 万個。CRuby は通る）。Array のまま渡す経路が要る（旧 L74）。
- [ ] `[P2][M]` 要旨: 後始末されないもの。違う文字列の eval のコード（1 回約 2.5 KB）、`load` の単位、`Class.new { }` の `eval_scopes` / `crefs`、`Vm::string_scopes`、`Random.new` の生成器の表、Regexp の thread-local の表、名前を作り続けるときの shape の表（旧 L21・L26・L131・L136・L138・L394・L493）。
- [ ] `[P3][M]` 要旨: 入れ子の `run` が残る経路: クラス本体・`method_missing`・`call_proc` など（旧 L133）。
- [ ] `[P3][S]` 要旨: 遅い所。Integer と Float の混合は 1 回約 290 命令（確認 12-24、`x * 1.5`）、`super` に inline cache が無い、protected は cache に入れない、`return` の orphan 判定が線形、メソッドの定義で全部の cache が無効になる（旧 L192・L218・L308・L378・L397）。
- [ ] `[P3][S]` 要旨: 計測は番地に敏感。同じ `run_body` でも置かれる番地で cycles が 1.96G〜2.46G に分かれた（2026-12-10、while）。sp4 で 1 commit につき 2 つ以上の並びを測る。命令の取り出しを各 arm に複製する案は測って採らなかった（trials `2026-12-10-garuby-disp1`）（旧 L460〜L463）。
- [ ] `[P3][M]` 要旨: builtin の呼び出しで frame を積む費用が 1 回約 25 命令。user 2026-11-27「今のままでよくて、TODO にいれときましょう」。案: 要る項目だけの軽い frame、または入れ子の `run` に入るときだけ名前を残す（旧 L202）。
- [ ] `[P3][M]` 要旨: backtrace のラベルを例外ごとに String で作る。例外を制御に使う loop で重い。生の値で持って表示のときに作る（docs/frames.md）。いまのコードでどこまでそうなっているかは確かめていない（旧 L449）。
- [ ] `[P3][S]` 要旨: 小さい無駄。`dup` のたびの `intern("initialize_dup")` / `intern("initialize_copy")`（builtins.rs。insn.rs の intern 済みの Sym にする）、`"k".size` の `opt_size` までの道、インタプリタの `Math.sqrt` は 1 回約 650 命令（確認 12-24）、同じ block から作るたびに別の Proc（旧 L79・L80・L199・L309・L324）。
- [ ] `[P3][S]` 要旨: 測っていない負荷: `method_missing` の多用、ブロック呼び出しと `*rest` を持つメソッドの呼び出しの命令数（旧 L292・L326）。
- [ ] `[P3][M]` 要旨: BASSAN とコンパイラの整理。命令の定義の重複を生成に（design.md 5.4）、`Inst::can_raise` が大雑把、使われない値を消す、`Op` を 16 から 8 バイトに、環境の逃げ解析、`defined yield` と super の site が `--dump` で `:+` と出る（旧 L174〜L188・L374〜L386）。
- [ ] `[P3][S]` 要旨: コンパイラの上限で panic する。多重代入の `*rest` の前後の左辺が 65,535 個超（`pack16`）、ブロックの入れ子が 65,536 超。`fixnum(..).unwrap()` が残る所も、範囲外の入力で panic しうる（旧 L106・L318・L325）。

## heap と GC

- [ ] `[P2][M]` 要旨: rooting の監査の残り（docs/gc.md「The audit of the rule」）。jit/build.rs・jit/lower.rs は一部しか読んでいない。`gc_sites.rb` が「参照なし」と出した 905 呼び出しは読んでいない。例外で抜けるとき `ec.roots` を戻さない経路が vm.rs・jit/ にあるか数えていない。安い案: home の無い参照を jissan の verifier に拒ませる。builtin を足すときの決まりは CLAUDE.md（旧 L406・L431）。
- [ ] `[P2][S]` 要旨: GC stress のときだけ、凍結した object の singleton class への `undef_method` の文言が変わる（確認 12-24）。actual: `can't modify frozen Class: #<Class:#<Object>>`、expected: `can't modify frozen Object: #<Object:0x...>`。`find_of_class` が object を見つけられない形で、singleton class の sweep か ClassId の使い回しを疑う。再現は旧 L421。
- [ ] `[P2][L]` 要旨: heap の作り直しの残り（docs/heap2.md 6 章）。H2 は、Array と String が block に移ったので、literal とレジスタから `Vec` を通さずに作る所だけ。H3（世代別）は数字で決める: binary_trees `--jit` の GC の copy は約 16 %（perf）（旧 L36・L404）。
- [ ] `[P3][S]` 要旨: `Semispaces` は抜けた側の page を返さない。live 3.5 KB でも VmRSS 149,828 kB の例。案: 次の周期に使いうる分を超える部分だけ `madvise`（`unsafe` +1）。sp4 の時間と合わせて決める（旧 L417・L412 (9)）。
- [ ] `[P3][S]` 要旨: heap の測って決める小さな件。`false` を 0 から動かすか、`EXTERNAL` の `TypeId` の照合を外すか、縮まない Array / String の block を copy のときに詰めるか、strict provenance（docs/unsafe.md 4.3）、`jit_aref` の命令数（旧 L405・L412〜L416）。
- [ ] `[P3][S]` 要旨: Rails の環境を読んだ後、生きている Ruby のヒープは 7.7 MB（GC の回数 42）なのに、ヒープの領域の RSS は約 30 MB（load-1 12-25、1 回、当て木つき）。半空間の相手の側と、広げ方の分。上の「抜けた側の page を返さない」と一緒に見る。
- [ ] `[P3][S]` 要旨: 検査の範囲。`GARUBY_GC_STRESS_CALLS=1` は機械語から機械語への call を覆わず、大きい Array で 2 乗になる（rubyharness の 12 本が 600 秒超）。`fresh-ranges` の fault は Rust の backtrace が出ない。`make test STRESS=1` に `GARUBY_GC_POISON=1` を足すかは未決で、費用は小さい（旧 L407・L410・L412 (6)〜(8)・L418・L419）。
- [ ] `[P3][S]` 要旨: Fiber 1 本が address space を 32 MiB 取り、中断したまま捨てると GC まで返さない。機械スタックの上の Rust の値は drop されない（旧 L51・L424）。
- [ ] `[P3][S]` 要旨: 例外が handler に着く前に持つ Value（`jump.value`・`extra`）は root でない。builtin がエラーの経路で Ruby を呼ぶと古い参照になる。起きる経路は見つけていない（旧 L107）。
- [ ] `[P3][S]` 要旨: singleton class の ClassId を使い回すので、class の `object_id` が死んだ class と同じになりうる（旧 L422）。
- [ ] `[P3][S]` 要旨: 外部メモリは Bignum の limb だけを数え、計算の途中の `BigInt` は数えない。nightly の Miri で fdlibm.rs:813 の `core::f64::INFINITY` に deprecated の警告が出る（旧 L414・L435）。

## 言語と組み込み

組み込みは足してよい（user 2026-12-24、CLAUDE.md）。CRuby の出力を正解にし、使わないコードの速さと起動の命令数を増やさない（初めて使うときに読む: docs/lazy-core.md）。

### 黙って違う結果になる・止まらない

- [ ] `[P3][S]` 要旨: sem-1 の残り（確認 12-23）。lambda の中の block を Proc にして lambda が戻った後に呼ぶと、その `$~` は外のメソッドと共有されない（docs/frames.md 1.3）。`"x" =~ 1` は actual TypeError・expected NoMethodError（`1 =~ "x"` を呼ぶ）。MatchData に `==` / `eql?` / `hash` が無く `uniq` が効かない。`String#byteindex` / `byterindex` / `count` が無い。`UncaughtThrowError#to_s` が message を tag で format しない。`Time#initialize_copy` が無い（`w88fix_time_class_dup_1223` の最後の 2 行、expected: TypeError）。凍結した例外の `raise` は backtrace を付けない（expected: nil）、`raise frozen, "m"` は FrozenError、例外クラスの上書きした `self.new` は `raise` から呼ばれない（actual はどれもふつうに投げる）。`Thread.new` はブロックなしのとき ThreadError でなく StandardError。
- [ ] `[P2][S]` 要旨: 何もせずに成功したふりをする builtin（確認 12-24。coverage を広げれば、ほかにもありうる）。`[1, 2, 1].index(1, offset: 1)` が `offset:` を無視して `0`（expected: `2`。`find_index`・`rindex` も）、`ENV["X"] = "7"` が子プロセスに届かない、`ENV["TZ"]=` が効かない、`$;` を見ない、`attr_accessor "a b"` と凍結した class の `attr_accessor` が通る、`Object.new.instance_variable_get("a")` が NameError にならない、`# shareable_constant_value:` が凍結しない。使えない指定は、直すか NotImplementedError にする（旧 L7・L93・L122・L243・L518 (6)）。
- [ ] `[P2][S]` 要旨: builtin の中から再定義された演算子を呼ぶ回数と場所の違い。`Integer#<` を再定義すると `3.times { }` が actual 0 回・expected 4 回。`Integer#==` を再定義すると `[1].include?(2)` が actual false・expected true（どちらも確認 12-24）。`Array#map` を上書きすると `collect` も変わる（確認 12-24、prelude の委譲）。Rational の丸め・べき乗と Complex の極形式には Ruby の算術が残る（旧 L49・L120・L195）。
- [ ] `[P2][S]` 要旨: jitfuzz で見つかったインタプリタの遅さ（確認 12-24、出力は CRuby と同じ）。seed 200605（生成器 b1a94bc）は 19.4 秒（CRuby 0.4 秒）、940245（860b1bd）は 28.6 秒（0.6 秒）。原因は未調査。bignum の 2 乗の繰り返しも遅い（40688、流していない）（旧 L50・L51）。
- [ ] `[P3][S]` 要旨: jitfuzz seed 992081（生成器 e054df9、確認 12-24）: actual `TypeError: no implicit conversion of K0 into Array`、expected `TypeError: Array can't be coerced into Integer`。`K0#a=` が Array を入れた後の演算で、原因は見ていない（旧 L519）。

- [ ] `[P3][M]` 要旨: refined の send を inline cache に載せる（docs/refinements.md 5 章）。いまは `using` のある file の算術が、`--jit` でもインタプリタの send の速さ（1 回 約 750 命令）。関数 → scope が 1 つの間は普通に cache を埋める案
- [ ] `[P3][S]` 要旨: refinement の残り（docs/refinements.md 6 章）。`refine(Kernel) { def format }` が `Kernel.format` でも呼ばれる（expected: 呼ばれない。module_function の特異メソッドの写しが無い）、`Refinement` の `dup` / `allocate`、`Kernel#public_method` が無い、pattern の中の refined `Array#[]`
- [ ] `[P3][S]` 要旨: 別の self に付け替えた block の `super` で、次の method の場所（`Holder`）が新しい self の祖先に無いと、最初の出現から辿る（handoff/rev-ref/t2/heldaway.rb、review 12-24）。CRuby は method の self の祖先を辿り続ける
- [ ] `[P2][S]` 要旨: モジュールの method の別名の中の `super` が、そのモジュールの最初の出現から辿る（CRuby の test_refinement.rb の `..._with_aliases`、確認 12-24）。`alias` した entry がどの class のものかを持っていない。Binding の `eval("super()")` も、method が終わった後は最初の出現から（`second` の形、rev-ref/t2/bindocc.rb）。別名の写しの写し（`define_method(:b, N.instance_method(:b))`、N の b は M の a の写し）の中の `super` も違う（t2/dmcopy.rb、actual `[:M, [:K]]`、expected `[:M, [:L, [:K]]]`）
- [ ] `[P2][S]` 要旨: class と superclass の両方に prepend / include してあるモジュールに、後から `M0.include N` したときの祖先の列（確認 12-24）。actual `[M0, N, C3, M0, N, C2, ..]`、expected `[M0, C3, M0, N, C2, ..]`（`Vm::mix_in` の行き渡らせ方。jitfuzz の super_mix が見つけた、refinement とは無関係）

### 例外と backtrace

- [ ] `[P2][M]` 要旨: 引数の数の ArgumentError に、呼ばれる側の frame が無い（確認 12-24）。`def two(a, b)` を `two(1)` で呼ぶと expected の先頭は `in 'Object#two'`、actual は呼んだ行から。lambda は actual `Proc#call`・expected `block in <main>`。`C.new(1)` の `C#initialize` も同じ。`enter_func` が frame を積む前に検査する（旧 L45・L100・L101・L366 (1)）。
- [ ] `[P2][M]` 要旨: `<internal:prelude>` や `<internal:rational>` の行が backtrace に出る（確認 12-24。`each_slice(0)`・`File.binread`・`Complex#to_i`）。CRuby は呼び出し元の行にする。内部の frame を表示から隠す共通の処理が要る（旧 L101・L260・L265・L444）。
- [ ] `[P2][S]` 要旨: 名前の無い class / module のメソッドのラベル。actual `"#f"`、expected `"f"`（確認 12-24、vm.rs の `method_label`）。定数の代入で名前の付いた Struct の `B[]` も actual `'.[]'`。直したら jitfuzz の focus.rb の回避を外す（旧 L46・L518 (5)）。
- [ ] `[P2][S]` 要旨: 例外の API の欠け（12-26 確認）: `LocalJumpError#exit_value`、`NoMethodError#args`、`KeyError#key` / `receiver`、`raise` の `cause:` 以外のキーワード（actual NotImplementedError、expected TypeError）、`raise(E, "m", ["bt:1"])` を捕まえないときの表示（未確認）（旧 L3・L47・L59・L94・L99・L116・L122・L138）。
- [ ] `[P3][S]` 要旨: 余分・不足の frame（確認 12-24）: 凍結した Array / String への `<<`、リテラルの `[Float::NAN, 1.0].max`、default proc の `Hash#[]`、`break from proc-closure` の `Proc#call` は余分。`rescue` 節の `caller` は 1 段少ない。`Struct` / `Range` の `new` とラベル `Class#new` は旧 L366 (2)（旧 L65・L126・L131・L443）。
- [ ] `[P3][S]` 要旨: エラーの文面（確認 12-24）: 必須キーワードがある method の `; required keyword: a`、`$.=` に `to_int` が String を返すとき、singleton class への `undef_method` の名前と receiver（`Math` / `#<Class:Math>`）、`Struct.new(1, 2)`・`Struct.new("lower")`、`transpose` の大きさ、`def m(a, **nil)`、`remove_method` / `undef_method :initialize` の警告、同じ並びの `Array#max` の値（旧 L48・L194・L198・L442・L443・L518 (5)）。
- [ ] `[P3][S]` 要旨: 警告の仕組みが少ない（unused block、`respond_to?` is defined here、regex literal in condition ほか、約 15 本）。`-W` の段階と `Warning` の category から（旧 L239）。
- [ ] `[P3][S]` 要旨: SystemStackError は 10,000 frame で出る（CRuby は約 10,900 段）。逆に CRuby が SystemStackError にする深い入れ子の `==` や長い `eval` を garuby は通す（`deep_nested_eq_stack_1124`・`cstack_overflow_1206`、確認 12-24）（旧 L13・L446・L510）。

### コンパイラと VM の言語機能

- [ ] `[P2][L]` 要旨: 無い機能（確認 12-24）: `TracePoint`、`Marshal`。`Proc` のサブクラスの `new(args)`（旧 L2・L3・L279）。
- [ ] `[P2][M]` 要旨: `__callee__` が無い（確認 12-24）。alias で呼んだ名前が frame に無い（旧 L6・L120 (a)）。
- [ ] `[P3][S]` 要旨: 同じ object にならないもの（確認 12-24）: `# frozen_string_literal: true` のリテラル、`-"str"`、`nil.to_s`、`Symbol#name`、`defined?` と `__FILE__` の String（凍結もしていない）。CRuby は同じ object（旧 L7 (3)・L108・L331）。
- [ ] `[P3][S]` 要旨: eval と Binding の残り（docs/eval.md の E5 の末尾）（確認 12-24）: 分割代入の引数を持つメソッドの eval の `super`、`Binding#implicit_parameters`、凍結した String の `instance_eval` の `def`（expected: TypeError）。ブロックから作った binding は、レジスタの変数を見られない（`cov_clo316_1201`）（旧 L19・L20・L25・L26・L105）。
- [ ] `[P3][S]` 要旨: singleton class と prepend の端（確認 12-24）: `Sng.new.singleton_class.new` が class の `new` を通らない、`undef_method` の後の `private :g` が NameError にならない、`#<Class:#<Object>>` にアドレスが無い（`"#{o}"` で `to_s` が String を返さないときも）（旧 L48・L78・L197・L346・L518 (6)）。
- [ ] `[P3][M]` 要旨: singleton class の singleton class の継承（ruby/spec の language/singleton_class・metaclass の 6 例、sem-3 12-24）。`class C; class << self; class << self; def h = 1; end; end; end; Class.new(C).singleton_class.h` が actual NoMethodError / expected 1。`C.singleton_class.singleton_class` の superclass が `#<Class:#<Class:Object>>` にならない。
- [ ] `[P3][S]` 要旨: `|a, |` の lambda の arity（sem-3 12-24）。`lambda { |a, | a }.arity` が actual -2 / expected 1、`.call(1, 2)` が通る（expected: ArgumentError）。proc の arity も 1。
- [ ] `[P3][M]` 要旨: `&pr` で渡した Proc を `&b` で受けると別の object（sem-3 12-24、ruby/spec の method・lambda の 3 例）。`def m(&b) = b; q = proc { }; m(&q).equal?(q)` が actual false / expected true。`BlockRef` が元の Proc を持っていない。`(1..3)` の literal が毎回新しい object なのも同じ種類（expected: 同じ）。
- [ ] `[P3][S]` 要旨: CRuby の parse / compile の警告を出さない（sem-3 12-24、ruby/spec の language で約 15 例）: Hash literal の重複した key、`when` の重複、使われない block（`strict_unused_block`）、`defined?` の void context。
- [ ] `[P3][S]` 要旨: 定数の一覧（確認 12-24）: 遅く作る `Math`・`Mutex` などが `Object.constants` に出ない。`Warning[:deprecated]` を立てた `deprecate_constant` の参照は NotImplementedError（旧 L81・L122 (b)・L354）。
- [ ] `[P3][S]` 要旨: `rescue M` の定数 `M` が class でないとき（sem-3 12-24、review）。`M = Object.new` に `===` を付けて `rescue M` が actual 受ける / expected TypeError。式（`rescue "str"`・局所変数・splat）は検査する。定数にも同じ検査を付けると raise 1 回・class 1 つあたり約 640 命令増えるので、`===` の inline cache が組み込みのものか、を見る安い形が要る。
- [ ] `[P3][S]` 要旨: `LocalJumpError#reason`・`exit_value` が無い（**[builtin]**、sem-3 12-24、review）。actual NoMethodError / expected `:return` など。
- [ ] `[P3][S]` 要旨: `(m..n).step(1).first(2)` で、Numeric の subclass の両端の `<=>` を 1 回多く呼ぶ（sem-3 12-24、rubyharness の `cov_numsub351_1202` の 3 行）。literal が range_init の `<=>` を呼ぶようになったので見えた。
- [ ] `[P3][S]` 要旨: review の残り（sem-3 12-24）: `->(a, **nil) { a }.call(**{a: 1})` の ArgumentError の文面（expected: `no keywords accepted`）、`hash` の無い BasicObject を key にする `[BO.new].to_h { \|a, b\| [a, b] }` が通る（expected: NoMethodError）、prism の写しが CRuby master より古く `unexpected void value expression` の判定が違う形がある（generated の seed 20014）。
- [ ] `[P3][S]` 要旨: `to_ary` の変換の残り（sem-3 12-24）: `[[1], obj].transpose` が `to_ary` を見ず IndexError（expected: 変換、できなければ TypeError）、`flatten` が `method_missing` の `to_ary` を見ない、`zip`・`product`（late.rb）が private な `to_ary` と `method_missing` を見ない。
- [ ] `[P3][S]` 要旨: メソッドの中の引数なしの `private` が既定の可視性に効かない扱い（CRuby は警告して private にする例があった、確認 12-24）、内部の source を読んでいる間の利用者の `def` の扱い、builtin からの呼び出しの可視性、`Proc` の `break` の生存の判定（同じリテラルの後の呼び出しに break しうる）、パターンの要素の読みで再定義した `[]` を呼ばないこと（最後の 3 つは確かめていない）（旧 L131・L257・L301・L306・L307）。
- [ ] `[P3][S]` 要旨: Float の Range と NaN（oc-5 2026-12-24、CRuby master）。`(6.5..7.5) === Float::NAN` #=> `false` (expected: `ArgumentError: comparison of Float with NaN failed: comparator returned nil`)。`cover?`・`include?`・`1.5..`・`..1.5` も。Integer の Range は両方 false。
- [ ] `[P2][M]` 要旨: `Method#to_proc` が arity -1・parameters `[[:rest, :a], ...]` の lambda を返す（sem-4 12-24、prelude.rb の Ruby の wrapper）。`method(:reg).to_proc.parameters` #=> `[[:rest, :a]]` (expected: `[[:req, :a], [:key, :k]]`)。native の Proc（method の呼び出しを持つ）が要る。`{a: 1}.map(&method(:reg))` は今は通る。
- [ ] `[P3][S]` 要旨: set.rb・lazy.rb・enumx.rb の stub（`to_set`・`lazy`・`chain`・`Enumerator#next` ほか）は、load 後に名前で送り直す（subclass の `Range#to_set` を見つけるため）ので、prepend した同名の method が最初の 1 回だけ 2 度呼ばれ、alias の写しは直らない（sem-4 12-24、late.rb・pack.rb は直した）。stub の owner より前の module だけを飛ばす探索が要る。
- [ ] `[P3][S]` 要旨: owner が違う（sem-4 12-24、総当たりで見つけた）。`Integer#finite?`・`infinite?`・`Float#div`・`remainder`・`Numeric#step`（Integer が持つ）は、CRuby では Numeric の method（`Integer.instance_method(:finite?).owner` #=> Integer / expected Numeric、`remove_method` が NameError にならない、prepend した Numeric の `step` が呼ばれない）。`Kernel#include`・`at_exit`（CRuby は private・`Kernel#include` は無い）、`Proc#clone`・`Float#round` の上書きの `super`（actual SystemStackError / expected: Numeric#round）。
- [ ] `[P3][S]` 要旨: `opt_not` の 2 つ目の速い経路が効いていない。`!` は BasicObject に定義されているのに `ClassId::OBJECT` と比べる（vm.rs、コードを確認 12-24）。結果は正しい。

### String・Regexp・Encoding

- [ ] `[P3][S]` 要旨: String の subclass（str-1 の review 12-24、同 `old_diffs.rb`）: `Sub#to_s`・`to_str` が actual Sub / expected String。`-sub`・凍結した `+sub` が actual String / expected Sub。Hash の key にした Sub の ivar が消える。
- [ ] `[P3][S]` 要旨: String の残りの差: prelude の `[]=`・`insert`・`slice!` が利用者の再定義した `[]`・`+` を呼ぶ。`insert(-1, 整数)` を受け付ける（expected TypeError、12-26 確認）。`Sub.new("a\xff")` が U+FFFD になる（未確認）。
- [ ] `[P3][S]` 要旨: `Range` / `Array` / `Hash` に自前の `initialize_copy` が無い（str-1 2026-12-24）。`class Object; def initialize_copy(o) = (p :called; super); end; (1..2).dup` が actual `:called` / expected 何も出ない（String は 12-24 に直した）。
- [ ] `[P2][M]` 要旨: encoding の段 2（docs/encoding.md 3・6）: `Encoding::Converter`、EUC-JP・Shift_JIS・Windows-31J の変換（表 約 35 KB、lead が了承 12-24: 段 1 と別の束で。表は CRuby の変換の結果から作る script を tools/ に置き、作り方を表の先頭に書く。使うときに読み、起動と heap を増やさない。railsbench の束 2 の残りが先）、ほかの 1 byte の encoding の変換。
- [ ] `[P2][S]` 要旨: `SecureRandom.alphanumeric` が NoMethodError（`random_number` が無い。rev-enc、前から）。
- [ ] `[P3][S]` 要旨: Proc の subclass（enc-1 12-24、`proc_class_label_1018`・前から）: `Class.new(Proc).new { }.class` が Proc（expected subclass）、`to_s` の class の名前。FrozenError の message が利用者の `self.to_s` を使わない。
- [ ] `[P3][S]` 要旨: 同梱の prism が CRuby のものより古い（enc-1 12-24、`cov_fn131_1130` の 760 行）: `# encoding=ascii-8bit` が actual BINARY / expected UTF-8。上げるときに `tools/gen_prism_ast.rb` で作り直す。
- [ ] `[P3][S]` 要旨: rev-enc の残り（docs/encoding.md 6）: 1 byte の Latin 系の大小と `succ`、`Symbol#inspect` の `\0`（expected `\x00`）、`casecmp?` の ß・ﬁ、`unpack("U*")` の過長の列、`unpack` の壊れた書式、`encode(replace: 壊れた String)`、StringIO の UTF-16 の `gets`・途中で切れた文字の `getc`・`ungetc`、`remove_const(:Encoding)` の後の `encoding`、`"é%5s"` の UTF-16、Regexp の中の GB18030 の 4 byte の文字（`other_char`、段 2）。
- [ ] `[P3][S]` 要旨: encoding の残りの差（docs/encoding.md 6）: `inspect` の結果の encoding（Struct・Set ほか）、UTF-8 でない名前のある source、`-E`、`crypt`。
- [ ] `[P3][S]` 要旨: 正規表現の残り（re-1 2026-12-24、docs/regexp.md 5）: EUC-JP・Shift_JIS のパターンの `\p{Greek}` など、ISO-8859-* の非 ASCII の大小、`Regexp.allocate.inspect`、MatchData が frozen でない String の本文を写す、自前の SyntaxError に source の抜き書きが無い。Shift_JIS・EUC-JP の `/i` と半角カナの `\b`（`(+"\xb1").force_encoding("Shift_JIS").match?(/\b/)` #=> false (expected: true)）、`# coding: us-ascii` の `/\p{Alpha}/`・`/\xff/` の encoding（actual US-ASCII / expected BINARY）、`eval('/#{"x+"}(a)\4/')` が RegexpError（expected SyntaxError）、壊れた String での `StringScanner#scan_integer`（ArgumentError / nil）と失敗した scan の後の `matched`、`{a: 1}.any?(/a/)` が ArgumentError（expected false）、`MatchData#inspect` の encoding、文字クラスが `/i` で約 100 個の選択肢になる式の遅さ（`[[:alpha:]]{3,40}?b`、1 文字 11 万命令）。
- [ ] `[P3][S]` 要旨: 空になりうる loop の中の後読みの選択は、失敗を覚えない（re-1 2026-12-24、docs/regexp.md 3）。`(?:a?(?<=(?:a|a){30}))*` のような、固定長で枝の多い後読みが loop の中にあると遅い。案: 後読みの中を独立した入れ子（先読みと同じ）として扱う。
- [ ] `[P2][M]` 要旨: frozen でない String への照合が、MatchData のために毎回本文を写す（re-1 2026-12-24、docs/regexp.md 5）。`s = "ab" * 200_000; i = 0; while i = s.index(/b/, i); i += 1; end` が 9,375 M 命令（CRuby 444 M）、長さの 2 乗。CRuby は本文を共有し、変えるときに写す。案: MatchData は String を指し、header の 1 bit で「照合が見ている」を示し、変える道（`Heap::with_string`）がその bit を見て先に写しを渡す。StringScanner の速さ（`ss_tok` が CRuby の約 5 倍の命令、Ruby で書いてある）も。
- [ ] `[P3][S]` 要旨: 文字の位置と byte の位置の変換（rev-re 2026-12-24、正規表現の外）: 非 ASCII の String で `while i = s.index("b", i); i += 1; end` が長さの 2 乗。`rindex`・`rpartition`・`slice!` の最初の 1 回が約 81 M 命令（late.rb の読み込みか。変更前から）。
- [ ] `[P3][S]` 要旨: String の欠け: `crypt`、`strip("x")`、`$/` が nil（expected `"\n"`）（旧 L23・L122 (d)・L127 (4)・L280。ほかは enc-1 12-24 に入れた）。

### 数・Range・Array・Hash・Struct

- [ ] `[P3][S]` 要旨: ブロックなしの `Float::INFINITY.step(Float::INFINITY, 1)` は actual `first(3)` が `[]`・`size` が 0 / expected（CRuby 97ba7325bc）`[Infinity, Infinity, Infinity]`・FloatDomainError。CRuby の側がブロックつき（0 回）と食い違っている（cruby-oddities 57）ので、直すかは CRuby しだい。
- [ ] `[P2][S]` 要旨: Range の残り（確認 12-24）: `bsearch`・`clamp` が無い。`(1..4.5).max(2)`・`(..2**64).max(2)`・`("a"..).first(2)`・`("a"..."e").max` が TypeError。`(nil..nil).inspect` が `".."`。`(1..9).max(1, 2)` が通る。`(1..).min_by(2) { break 7 }` が RangeError。`f(*(nil..nil))` は actual TypeError・expected RangeError（旧 L60・L102・L143・L518 (3)）。
- [ ] `[P2][S]` 要旨: Rational と Complex（確認 12-24）: （0.0 での `%`・`div`・`divmod` は sem-4 12-24 に直した、done.md）`(1/2r).fdiv(-0.0)` と `0.fdiv(-3/4r)` の符号。`Complex("2@1")`・`".5"`・`"1.5/2"` の読み。`Rational(Complex(1, 2), exception: false)`。`Complex(2, 0.0) ** -1`。`"3.0r/2.4R".to_r`。大きな指数の文字列。`Rational#instance_variables`（旧 L235・L265・L266・L518 (2)）。
- [ ] `[P3][S]` 要旨: Integer・Float（確認 12-24）: `5[0..1]`・`5[0, 2]` が NotImplementedError、`"%.3a"` が NotImplementedError、`Math.gamma(0.5)`・`erf`・`atanh`・`cbrt(22)` の最後の 1 桁（CRuby の glibc は正しく丸める。double-double が要る）、`fdiv` などの coerce の失敗の形（`cov_coerce300_1201`）（旧 L8・L13・L262・L367）。
- [ ] `[P2][S]` 要旨: rubyharness の `t/hand/garuby_*_1224.rb`（9489029）の差の残り（sem-2 12-24 に (1)(2)(5)(6) と Struct#select を直した）。(3) `Set[1]` が上書きした `Set#add` を呼ぶ: 再現できなかった（master と同じ出力）、元の file で確かめる。(4) `x = "a"; (+x).equal?(x)` が actual true / expected false（CRuby は literal が chilled な String で、`+` は複製する。garuby には chilled の印が無い、heap の flag の設計が要る）。
- [ ] `[P3][S]` 要旨: Bignum（docs/bignum.md）: 2**62〜2**63-1 の添字と個数、`1 << 2**32` の RangeError、`Random.new(2**70)`（確認 12-24）、割り算と文字列の読みが O(n²)（旧 L400）。
- [ ] `[P3][S]` 要旨: `Array#[]` に ArithmeticSequence を渡す形（12-26 確認）: `[1, 2, 3, 4][(0..).step(2)]` が actual TypeError / expected `[1, 3]`。範囲外は expected RangeError（旧 L243・L516・L518 (7)）。
- [ ] `[P3][S]` 要旨: Enumerator（docs/enumerator.md）（確認 12-24）: 値なしの yield を `|*a|` で受けると `[nil]`、`([1].each + [2, 3]).each_slice(2).size`、`Enumerator#inspect` のキーワード、ブロックなしの `then`、`Lazy#eager.size`・`tap_each`。確かめていない: `feed`、キーワードの転送、再帰した `inspect`（旧 L4・L112・L228・L232・L426）。
- [ ] `[P3][S]` 要旨: Struct・Data・Set（確認 12-24）: 循環した Struct の `==`（`recursive_hash_eq_1122b`）、Data の `singleton_methods` と `respond_to?(:new)` に内部の名前が見える、`Set#instance_variables` に `@hash` が見える、`Set.allocate`。確かめていない: 再帰の guard の表が Fiber ごとか（旧 L98・L111・L135）。
- [ ] `[P3][S]` 要旨: `allocate` が Range・Fiber で NotImplementedError、`Rational.allocate` が通る（確認 12-24）（旧 L114）。
- [ ] `[P3][S]` 要旨: 並びと表示の違い（確認 12-24）: `remove_const` して足し直した `constants` の順、`define_method` の引数の `inspect`（`dm(*)`）、`BasicObject.constants`、`instance_variables_to_inspect` を見ない、`module_function` の区間の `attr_*` の並び（旧 L103・L108・L132・L311）。
- [ ] `[P3][S]` 要旨: 手書きテストの差 1〜5 行の長い尾。t/hand で 378 本（2026-12-16、stdout の行集合）。1 本ずつ原因が違う。例: `endless_limits_1122` の 13 行目が actual NoMethodError `'>'`・expected `["ab", "cab", "c"]`（確認 12-24）。この整理では全部を流していないので、上の項目に入れていない個別の件は旧 L2〜L26・L93〜L145・L225〜L281・L509 を見る。

### IO・プロセス・時刻・ライブラリ

- [ ] `[P2][M]` 要旨: プロセスの残り（12-26 確認）: `fork`、`Process.times`、`GC.disable` / `enable`、`ObjectSpace.count_objects`、`ObjectSpace.each_object`（Class / Module だけ動く）。`system`・`spawn`・`wait`・`kill`・`trap`・`WeakKeyMap` は済み（旧 L438）。
- [ ] `[P2][S]` 要旨: `Kernel#pp` が `require "pp"` の前に無い（確認 12-24）。CRuby は最初の呼び出しで読む。ext.rb の仕組みで足す。
- [ ] `[P2][S]` 要旨: 読めない標準ライブラリ（確認 12-24）: `timeout` は `Thread.handle_interrupt`、`MonitorMixin` は `extend` で初期化されず nil。C 拡張（date・json・zlib・digest・socket・etc・psych）は rails 束 4、ripper・objspace は対象外。`logger`・`csv`・`ostruct`・`benchmark`・`tsort` は bundled gem で、gem の道が無い（旧 L139・L261）。
- [ ] `[P3][S]` 要旨: `ENV` の残り: `select`・`slice` ほか、名前に `=` を含むときの `Errno::EINVAL`（確認 12-24）（旧 L122 (c)）。
- [ ] `[P3][S]` 要旨: Time（確認 12-24）: `strftime` の `%U %W %G %V`・幅・フラグ。zone database が無い。`Process.clock_gettime(CLOCK_MONOTONIC)` は起動からの秒で、`CLOCK_REALTIME` が無い（旧 L9・L144）。
- [ ] `[P3][S]` 要旨: Random（確認 12-24）: `==`・`random_number` が無い（旧 L21）。
- [ ] `[P3][S]` 要旨: Fiber（確認 12-24）: `kill`・`Fiber[]`・`blocking?` が無い、`inspect` に場所と状態が無い。確かめていない: `docs/unsafe.md` 2.1 の検査していない決まり。x86-64 Linux だけ（旧 L134）。
- [ ] `[P3][S]` 要旨: StringIO の細部（`stringio_*` 9 本）、`Dir` と `File` の errno の端（旧 L127・L145）。
- [ ] `[P3][S]` 要旨: `$stdout.sync = true` でも行ごとに出ない。timeout したテストの止まった場所を見誤る。`sync=` を flush に結ぶ。`Process.kill` が無いので今回は確かめられなかった（旧 L511）。
- [ ] `[P3][S]` 要旨: `require` と `load` の端: `wrap`、`$LOADED_FEATURES` の書き換え、別の Fiber からの同時の require、埋め込みの `monitor.rb` / `rbconfig.rb` が `-I` より先に当たる。`rubylibdir` は build のときに照合先の ruby に聞くので、無い機械では空（旧 L132・L138・L139）。

## テストと道具

- [ ] `[P1][M]` 要旨: ruby/spec の失敗を減らす（段は関門に入った: docs/tests.md「関門の段」、基準は `tools/upstream/baseline/`）。(1) 値が違うもの（mspec の FAILED 約 1,460 件）を仕分けて直す順を決める。(2) 読み込めない 274 本の足りないもの（次の項目）。(3) 基準を上げる（直したら `ruby tools/upstream/baseline.rb raise` を流して commit）。
- [ ] `[P1][M]` 要旨: ruby/spec の読み込めないファイル（例が 0 個。language と core の 274 本、CRuby ではこの 274 本に 4,459 例。2026-12-24、garuby 7083a45・CRuby 97ba7325bc）を、足りないもの別に。少ない手間で多く動く順（左の数は「ファイル数 / CRuby の例の数」）。1 つ直すと次の足りないものが出るので、例の数は上限。**[builtin]** の印は CLAUDE.md の「builtin は増やさない」に当たりうるもの（lead が user に聞く）。
  1. `Kernel#fork`（private、`public :fork` が fixture に出る）が無い: **89 / 1,809**。S。`fork` は今 NameError（確認 12-24）。private メソッドを置いて NotImplementedError を上げれば load は通る（CRuby の fork 無しの機械と同じ）。**[builtin]**（stub）
  2. （済み、sem-3 12-24: `deprecate_constant` の後の `Math`、27 / 220）
  3. （済み、sem-3 12-24: `Time.method(:now)` が、Time の class method を 1 度呼ぶまで NameError だった。6 / 247）
  4. `Module#autoload` / `Kernel#autoload`（`autoload?` も）: **66 / 870**。M。**[builtin]**（遅延 require の仕組み）
  5. `Errno::ENOTEMPTY`・`ECHILD` などの定数: **16 / 116**。S。**[builtin]**（定数だけ）
  6. （済み、sem-3 12-24: main の `public` / `private` と `Module#attr`。8 / 128）
  7. （済み、ref-1 12-24: `refine`・`using`、main の `using`）
  8. `FileTest` module、`File::Stat#chardev?` ほか: **16 / 91**。S。**[builtin]**
  9. `Process.euid` / `uid`、`Process.waitall`: **15 / 85**。S。**[builtin]**
  10. `Marshal`: **2 / 481**（dump・load の本体。ほかに Marshal を使うファイルも）。L。**[builtin]**
  11. 残り: `Method#parameters` の eval の SyntaxError（1 / 53）、`require 'fcntl'`・`etc`・`io/nonblock`（3 / 66）、`Encoding.aliases`・`__callee__`（2 / 25）、`Dir#fileno`・`close` ほか（13 / 12）
- [ ] `[P3][S]` 要旨: `Array#sort` が比較を呼ぶ順と回数は CRuby の実装で、garuby は CRuby の少し前のものと同じ（3 要素 `[3, 1, 2]` で CRuby master は比較の順が変わった）。決まりではないので合わせなくてよい見込み。tests/rb の `fiber_builtin` は順・回数に依らない形にした。
- [ ] `[P3][S]` 要旨: `tools/gc_audit.rb --check` が 37 秒かかる（12-24、load 19）。毎回の関門に入っているので、速くする。
- [ ] `[P2][S]` 要旨: jitfuzz の残り（tools/jitfuzz/README.md）。`GARUBY_JIT_CHECK`・debug build での実行、site で変わる Symbol と `send(*array)`、Regexp / 文字列の eval、見つけた再現を tests/rb に足す仕組みが無い（旧 L44・L57 (6)）。
- [ ] `[P2][S]` 要旨: rubyharness の runner が死ぬと garuby が孤児で残る。直す patch（`setpriv --pdeathsig KILL`）は rubyharness 側で未適用。patch は前の session の scratch にあったので、残っていなければ作り直す（旧 L508）。
- [ ] `[P2][S]` 要旨: 照合先の CRuby が `cov_branch16_1128.rb`・`cov_branch26_1128.rb`・`todoAI_p3batch_1206.rb` で 4〜8 GB 以上を使い、`make test` を上限つきの scope に入れると runner ごと落ちる。CRuby の退行かテストの意図かは未調査（旧 L67 (8)）。
- [ ] `[P3][S]` 要旨: 既知の timeout。`known-hangs.list` は空になった（12-24）。STRESS の list は遅いだけのもの（`deep_nested_eq_stack_1124`・`gc_remset_overflow_1030`・`pgo_stackline_1210`・`cov_coerce300_1201`）と Thread が要るもの。STRESS の上限の境目: `const_owner_weak_1120`・`weak_side_tables`・`string_scanner.rb`（stress なしでは CRuby と同じ出力、確認 12-24）（旧 L7 (10)・L140・L156・L334・L430・L485 (e)・L492）。
- [ ] `[P3][S]` 要旨: 深い再帰は GC stress で遅い（`deep(300)` のブロックで数分）。JIT と無関係。debug の `cargo test` の `string_more.rb`（STRESS）は 60 秒の上限を超えることがある（旧 L62 (6)・L122・L425）。
- [ ] `[P3][S]` 要旨: debug build の `cargo test` で `fiber_deep_nest.rb` が SEGV（2026-12-16）。Fiber のスタックの下限の見積もりを疑う。その後の debug の `cargo test` は全部通っているので、直っている見込み。流していない（旧 L237 (4)）。
- [ ] `[P3][S]` 要旨: 数字の揺れ。PASS が回ごとに 1 行動く（乱数のテスト）、`p 0` の命令数が script の path で ±50K 動く（起動の関門は `-e 'p 1'`）、`make test` の間に rubyharness の corpus が変わる（旧 L72・L73・L99）。
- [ ] `[P2][S]` 要旨: 関門の重さ。GC stress と JIT を合わせた段（mt-jitstress、上限 120 秒、sp3 で 12 並列）で、単独なら 20〜70 秒の `cov_*` が、run ごとに違う数本だけ時間切れになり、PASS → FAIL に見える（thr-1 2026-12-26。`cov_fsl352`・`cov_implconv349`・`cov_fsmut334`・`cov_fn221`・`cov_fn295`、`cov_unorm335` は毎回）。並べると 4 倍以上かかる理由は測っていない。案: 時間切れだけを単独で流し直す（infra-1 の `mt_cmp.rb` の形）。mt-stress の `finalizer_gc_1123f`・`weakmap_gc_1123o` の 1 行目は、CRuby の `GC.stress` とも違う期待値なので、いつも不一致。
- [ ] `[P3][S]` 要旨: `docs/bassan.html` の古い記述: 「例外オブジェクトとクラスはまだヒープに無く…`raise "msg"` は書けません」（321 行目）と 9 章「まだ無い命令」。直したら artifact を republish する。`check_bassan_doc.rb` は 67 / 67（確認 12-24）（旧 L7 (9)・L333）。
- [ ] `[P3][S]` 要旨: vendor の prism に手を入れた（`errors_format.c`、synerr-1 2026-12-16）。saruby から写し直すと消える。prism を 2.3.0 以降に上げるときにこの差分を捨てる（旧 L505）。
- [ ] `[P3][S]` 要旨: この機械では Bash の sandbox が動かない（nested user namespace の制限）。作業は sandbox の外で行う（確認 12-24）（旧 L506）。

## 計測

- [ ] `[P2][M]` 要旨: 割り込みの残り（int-1 2026-12-24、docs/interrupts.md）。(a) 機械語の loop の検査（1 周 2 命令）を、loop の戻りの飛び先の書き換え（0 命令）に替えると、sp4 の時間で差が見えるのは yield（約 9 %）と inline_getter（約 3 %）だけ。数命令の loop でしか効かないので見送った。patch は trials `2026-12-24-garuby-interrupt-check/int1-jump.patch`（build も試験もしていない）。(b) インライン化した `times` / `each` / `map` は、割り込みで抜けた後、残りの周を Rust の loop で回す（元の機械語に戻らない）。Thread の切り替えに使うと、長い `n.times { }` が最初の切り替えの後ずっと遅くなる。(d) handler の中で作った Fiber の中で signal が来たときの順が CRuby と違う（review 12-24）。(e) `trap(sig, "文字列")` の文字列の SyntaxError の場所の書き方、`Signal.signame` の encoding（expected: ASCII-8BIT）。(c) Regexp の照合 1 回と、とても大きい Bignum の演算 1 回の途中では signal を見ない（CRuby は見る）。
- [ ] `[P3][S]` 要旨: Rust から block の機械語を呼ぶたびの割り込みの費用（blocks `--jit` の命令数 +3.6 %、int-1 2026-12-24）。機械語の呼び出しの上限を 2 語に書いている（真の値と、signal が 0 にする値。docs/interrupts.md 2）。案: 組み込みの反復の間は上限を書いたままにして最後に戻す（途中で抜ける道の全部で戻す必要がある）、上限が同じなら書かない。
- [ ] `[P3][S]` 要旨: backtrace に `<internal:…>` の行と `Kernel#__sleep` などの内部の名前が見える（review 12-24、前から）。
- [ ] `[P3][M]` 要旨: ベンチを増やす: 例外を投げるもの、`rescue` / `ensure`、メソッド探索、文字列。最適化を決めるときの偏りを減らす（旧 L496）。
- [ ] `[P3][S]` 要旨: LTO の効果を時間で裏取りする（命令数では 6〜14 % 減、`ideas/measuring/garuby-release-lto.md`）（旧 L500）。

## 後で決めること

- [ ] `[P2][M]` 要旨: rooting を静的に検査する lint（MIR の hazard analysis）を作るか。A: 作る（別 crate 約 1,000 行、nightly と `rustc-dev` の導入が要る、実行時の変更 0）。B: 動的な検査だけで行く（いまの STRESS_CALLS と fresh-ranges）。C: `Value<'gc>` に作り直す（642 関数の署名）。おすすめは A（docs/gc.md「Preventing it by construction」）。user の返事待ちで、その間は B（旧 L517）。
- [ ] `[P3][S]` 要旨: eval の問い 3 と 4（docs/eval.md 7 章）は既定で作ったまま、返事はまだ: `TOPLEVEL_BINDING` はその名前を持つ主のスクリプトだけ（変えるなら `TOPLEVEL_BINDING_ALWAYS`）、違う文字列の eval のコードの漏れ（問い 4 の (a)）。問い 1 と 2 は「違いとして受け入れる」に決まった（user 2026-12-26）（旧 L18・L25 (7)）。
- [ ] `[P3][S]` 要旨: `Did you mean?` と error_highlight を出すか。いまは出さず、テストの期待値は `--disable-error_highlight` で作る（旧 L453）。
- [ ] `[P3][S]` 要旨: `cargo test --release` と debug のどちらを関門にするか。両方を流す回と片方の回がある（旧 L118）。
- [ ] `[P3][L]` 要旨: 後にすると決めたもの: arm64（user 2026-12-22「いいよ」）、`--jit` を既定で入れること（「そうね」= 既定 off）、世代別 GC、Ractor（docs/current_goals.md）。TracePoint を入れるときは、ivar の転送（docs/ivar.md「Forwarding」）を止める仕組みが要る（旧 L484）。
- [ ] `[P3][L]` 要旨: 夢の選択肢: Rust から VM を一切起動しない（user 2026-11-27「まぁつまんなくはあるんだよね。『絶対に Rust からの VM 起動を許さない』と extreme を狙うのはアリ。だけど、ASTrust と比較しづらくなるから、いいかな。TODO に夢的選択肢としてかいておいて。」）。そうすれば Fiber の切り替えに機械スタックの切り替えも `unsafe` も要らない（旧 L204）。

## 有効な決定と user の言葉

- user 2026-12-22「fable team 使っていいので JIT 進めましょう。」「最高速の Ruby 処理系作りましょう。」「性能を最優先で」。返事（docs/jit.md 8 章の問い）: backend は自前の x86-64「いいよ」、call は「インライン化の話もあるよね　でも基本は call/ret で後で検討でもいいと思う」、既定 off「そうね」、arm64 は後「いいよ」。docs/jit-survey.md の問いは「おまかせ。性能最優先」、monoruby を比較に足す「いいね」（旧 L29）。
- user 2026-11-29「おまかせします。sonnet で解決する todo をじゃんじゃか解決しちゃって。」: 照合先のはっきりした `[S]` は sonnet に出してよい（旧 L27）。
- user 2026-11-27「テスト中の異常な待ちは生産性を下げるので注意してください」「並列度は他のセッションも走ってるから低く行きましょう」: 関門の回し方と `JOBS` 2 は CLAUDE.md（旧 L150〜L155）。
- user 2026-11-30「11-26 はインチキしていたのを是正したんだね」: ブロック・移動する GC・例外の `Result` の無い版の数字は目標にしない（旧 L85）。

- [ ] `[P3][S]` 要旨: jitfuzz の seed 1..200 の `interp` の差 3 件（sem-2 12-24、92ad734 の binary でも同じ、つまり今回の変更とは無関係）: seed 58（Hash と Integer を比べる）、113（Hash に `<`。seed 541・923 も同じ、ref-1 12-24。`Hash#<`・`<=`・`>`・`>=` が無い: actual NoMethodError、expected `{a: 1} < {a: 1, b: 2}` #=> true）、156（`KN can't be coerced into Integer`）、と timeout 2 件（105・145）。`ruby tools/jitfuzz/one.rb --garuby <binary> <seed>` で見る。
- [ ] `[P3][S]` 要旨: `catch(:c) { p caller_locations(0).map { |k| [k.lineno, k.label] } }` の `Kernel#catch` の行が actual 196（prelude の行）/ expected は呼び出し元の行（jitfuzz の `iterate`、jit-inline2 2026-12-24。`--jit` 無しで出る）。
- [ ] `[P3][S]` 要旨: `Array` / `String` / `Hash` に自前の `freeze` が無い（jit-inline2 2026-12-24）。`Array.instance_method(:freeze).owner` が actual `Kernel` / expected `Array`（String・Hash も同じ）。そのためトップレベルの `def freeze(a)` が優先され、`[1].freeze` が actual `NoMethodError: private method 'freeze' called` / expected は凍る。
- [ ] `[P3][S]` 要旨: singleton class はあるがメソッドは無い object の NoMethodError の文面（jitfuzz `iterate` seed 1735、2026-12-24、JIT とは無関係）。`o = C.new; o.singleton_class; o.none` が actual `undefined method 'none' for an instance of C` / expected `undefined method 'none' for #<C:0x...>`。凍った object への `def o.x`（FrozenError）の後も同じ。
- [ ] `[P3][S]` 要旨: 凍った Array への `a << 1` の backtrace に `'Array#<<'` の行が余分に出る（review のプログラム a4、2026-12-24、JIT とは無関係）。actual `["1:in 'Array#<<'", "1:in ..."]` / expected は呼び出し元の行だけ（CRuby の `opt_ltlt` は frame を作らない）。
- [ ] `[P2][S]` 要旨: oc-6 の review（2026-12-24）で見つけた、JIT と無関係な CRuby との違い（再現は `~/ruby/src/trials/2026-12-22-garuby-jit-teams/handoff/rev-shape/` の repro/ と a/n1.rb）。(1) 凍結した object の `extend`: `Object.new.freeze.extend(Module.new)` が actual 通る / expected FrozenError（`singleton_class.include(M)` も）。(2) `(k..k)` のリテラルで `k <=> k` が nil: actual Range ができる / expected ArgumentError。(3) `[1] + h`（`h` は `to_ary` を持つ）: actual TypeError / expected `[1, 2]`。(4) Hash の key の `hash` を呼ぶ回数: `{h => 5}[h]` が actual 3 / expected 2、空の Hash の `[h]` が actual 1 / expected 0。
