# Thread（thr-1、2026-12-25）

意味は CRuby と同じ。1 本の native thread の上で、Ruby の Thread を 1 本ずつ動かす（並列には動かさない）。
待つのは `Vm::blop_wait`、眠るのは engine の `pump`（[io.md](io.md) 2）。割り込みの検査は [interrupts.md](interrupts.md) のものをそのまま使い、増やさない。

## 1. 形

- **Thread は Fiber の上に作る。** Thread を 1 本作ると、Fiber の表（`src/fiber.rs`）に root の fiber が 1 つ増える。native の stack・register・frame・GC・JIT・C 拡張の切り替えは Fiber と同じ部品（`fiber_os::switch`、`cext::around_switch`）で、新しい `unsafe` の切り替えは無い。
- Thread の表 `Vm::threads`（`src/thread.rs`）: 1 本ごとに object・root の fiber・いま動いている fiber・状態・待っている blop・届いた割り込み・`handle_interrupt` の mask・報告の設定。0 番が main。
- fiber は作った Thread のもの。ほかの Thread から `resume` すると FiberError（`fiber called across threads`）。表の番号は使い回すので、比べるのは使い回さない番号（`Fiber::of` = その Thread の最初の fiber の通し番号）。
- **2 本目を作るまで、表は main 1 つだけ**で、timer も無く、待つときは今までどおり自分で pump する。
- 終わった Thread は、値・例外・local を object の隠し ivar に写して表から消える。表は生きている Thread だけを持つので、終わった Thread は普通の object として回収される。

| 状態 | `status` | 中身 |
|---|---|---|
| 走っている・run queue にいる | `run`（kill の途中は `aborting`） | run queue は FIFO |
| 待っている | `sleep` | blop の `Id` を 1 つ持つ。期限の無いものは「deadlock と数える / 数えない（`sleep`）」を区別する |
| 終わった | `false` / 例外なら `nil` | |

## 2. 待つ

Mutex・ConditionVariable・Queue・SizedQueue・Monitor・`join`・`value`・`sleep`・`Thread.stop` は、どれも**期限つき（または期限なし）の `Op::Timer` を `blop_wait` で待つ**。起こす側は `Slab::complete` でそれを終わらせる。IO と同じ 1 本の道なので、kill・raise・signal・期限の扱いも 1 か所になる。

- 待ち行列は `Threads::waiters`（FIFO、1 本）。1 件が（番号・Thread・何を待つか・起こされたか）。Mutex や Queue の object は待ち手を持たない: `unlock` や `push` は、待ち手が居るときだけ、その object を待つ先頭を探す。
- `ConditionVariable#signal` が起こすのは、その `wait` の中の sleep だけ。`wait` の途中で走っている `trap` の handler の sleep は起こさない（`Waiter::held`）。
- 起こされた側は必ず条件を見直す（起こされてから走るまでに、ほかの Thread が取っていることがある）。
- **起こされたのに例外で抜けるときは、起こされたことを次の待ち手に渡す**（失うと、物があるのに全員が眠る）。
- `Vm::park` の順番は「済んだか → 割り込み → ほかの Thread に切り替え → 誰も走れなければ pump」。**完了と cancel が重なったら完了が勝つ**。割り込みは直後の検査で届く。
  byte を動かさないもの（`Timer`・`Poll`: Mutex・Queue・`join`・`sleep`・`select`）は割り込みが先（CRuby と同じ。`handle_interrupt` の block を出てから届くと、届く場所が変わる）。失うものは無い: 起こされたことは次の待ち手に渡る。
- **割り込まれてはいけない待ち**（`Mutex#sleep` が lock を取り戻す所、`p` の書き出し）は `Vm::uninterrupted`。割り込みと signal は、その後に見る。
- 費用: 誰も待っていない Mutex の `unlock` は待ち手の列を見ない（種類ごとの数だけを見る）。待ち手が居るときは先頭から探すので、別々の Queue で待つ Thread が 1,000 本あると `push` 1 回が約 8,000 命令増える。

Mutex の持ち主は「fiber の通し番号と Thread の番号」の Integer 1 つ。Thread が終わると、その番号を持つ Mutex は開いたものとして扱う（持っている Mutex の一覧は作らない）。終わるときに、それを待っている Thread を起こす。

Mutex・ConditionVariable・Queue・SizedQueue・Monitor は Rust で書く: 途中で切り替わらない（3 章）。

## 3. 切り替えてよい所

切り替えるのは 2 つの所だけ。どちらも、もともと Ruby のコードが走りうる所で、「割り当て・呼び出しをまたいで heap の値を Rust の変数に持たない」（[gc.md](gc.md)）が守られている。

1. **待つ所**（`park`）と `Thread.pass`。
2. **割り込みの検査**（`Vm::check_ints_at`）: loop の先頭、呼び出しの戻り、`rescue` の終わり、組み込みがブロックを呼ぶ間。

| 途中 | 切り替えるか |
|---|---|
| 組み込み（Rust） | 切り替えない。呼んだブロックや `<=>` の中では切り替わる（Fiber と同じ） |
| 組み込み（garuby 自身の Ruby、`<internal:…>`） | いちばん上の Ruby の frame がそれで、利用者のブロックを受けていなければ、切り替えない（CRuby では C の関数の途中）。1 ms 後にもう一度見る。待つ所では切り替わる。`each` のようにブロックを受けたものは、空のブロックで回り続けることがあるので切り替える |
| core の一部の読み込み中 | 切り替えない |
| GC・`dmark`・`dfree` | 検査が無い |
| C 拡張 | C のコードの途中では起きない。C が Ruby を呼んだ先と `rb_thread_check_ints` では起きる（CRuby と同じ）。C の frame は、その Thread の native stack に残る。`rb_thread_call_without_gvl` は今までどおりその場で呼ぶので、待つ間は全 Thread が止まる |
| `Mutex` を持っている | 切り替える（ほかの Thread は `lock` で待つ） |
| `trap` の handler | 切り替える。別の signal は、その handler が終わるまで待つ（印は context ごと: `Ctx::held`） |
| 例外・`throw` が飛んでいる途中 | 検査が無い。止まった所で見る |

## 4. 時間切れ

- timer は `timer_create`（`SIGEV_THREAD_ID`、`SIGVTALRM`: CRuby が自分用に取っている signal。`trap` は断る）。C のライブラリの `read`・`write`・`connect`・`flock` などは続く（`SA_RESTART`）が、`nanosleep`・`poll`・`select` は `EINTR` で戻る（signal(7)。CRuby では timer が別の native thread なので戻らない）。戻り値を見ない拡張は短く眠る。子 process には timer も handler も残らない（tests/rb/thread_child.rb）。handler は interpreter の thread で走り、`interrupt::tick` が印を立てて arm するだけ。signal と同じく、もともとある検査が失敗する形なので、通常の道に命令は増えない。
- **印と予定は一緒に消す**（`Threads::forget_tick`）: 鳴ったのに `tick_at` が残ると、二度と仕掛からない（ほかの Thread が終わった後に鳴ったとき、signal の handler が例外を投げたとき）。
- **1 回ずつ仕掛ける**: 走れる Thread がほかに居るか、待っている blop に fd か期限があるときだけ。次の時刻は、fd があれば 10 ms 後、なければ「持ち時間の残り」と「いちばん近い期限」の早い方。全員が待っているときは仕掛けず、pump で眠る。
- 検査では、`pump` を時間 0 で 1 回（計算中でも、よその Thread の IO と期限が進む）、持ち時間（100 ms、CRuby と同じ）を使い切っていて走れる Thread が居れば切り替える。
- 機械語の loop は、今までの印で抜けて、interpreter が切り替える。inline 化した loop に戻れない件は、費用を測って見送った（interrupts.md 6）。

## 5. 割り込み

`Thread#raise`・`kill`・`wakeup`・signal は、どれも「相手の表に積む → 相手が待っていれば起こす」。走っている Thread が自分に向けたものはその場で起こる。

- 届くのは検査の所。相手が待っている blop は、済んでいなければ捨てる（`Read` / `Write` は `EINTR` で返り、buffer を戻してから）。
- **signal の handler は main だけ**。ほかの Thread の検査で見つけたら、main を先頭に入れて切り替える。
- **kill** は `Jump` の 1 種（`JumpKind::Kill`）。`break` や `throw` と同じ道を通るので、`rescue` は捕まえず、`ensure` は走る。Thread の入口で止まる。main への kill は `SystemExit`。
- `handle_interrupt` の mask は Thread ごとの stack。積まれた順に、mask が許す最初のものを届ける。`:on_blocking` は待つ所だけ。block を出るときにもう一度見る。Thread を作ると mask を写す。
- `abort_on_exception` は、main にその例外を積む。`report_on_exception` は、終わるときに `$stderr` へ書く。

## 6. GC の root

生きている Thread は全部 root: object、いま動いている fiber と root の fiber（どちらも `Fibers::is_root`）、`resume` の鎖（今の規則のまま）、積まれた割り込み、mask、待ち手の相手、`$?`。それ以外の fiber は、今までどおり object に届いたときだけ生きる。C 拡張の frame と `setjmp` の列は `Ctx` にあり、Fiber と同じ扱い。

## 7. 誰のものか

| もの | 持ち主 |
|---|---|
| `Thread#[]`・`key?`・`keys` | fiber（root の fiber の分は Thread の object に置き、終わった後も読める） |
| `thread_variable_get` | Thread の object |
| `Fiber[]` | fiber。Thread を作ると写す |
| `$~`・`$_` | method の frame（今のまま）。Thread の block は自分の分を持つ（Fiber と同じ） |
| `$!`・`catch`・`inspect` の再帰の印 | context（今のまま） |
| `$?` | Thread。切り替えるときに入れ替える |
| `require` 中の file | 読んでいる fiber。同じ file を別の Thread が `require` したら終わるまで待ち、もう一度探す。`autoload` も同じ（読み終わるまで、定数は読んでいる側にだけ見える） |

**JIT**: 機械語の frame のまま切り替えてよい。切り替えるのは機械語が Rust を呼んだ中だけで、`rbx`・`r13` などの register は native stack に積まれ、`ec` の番地に頼る値（registers・frames の先頭）は context ごとに動かない。`jit_limit` は context ごとに入れ替える（どれも Fiber で済んでいる）。loop の中の検査は side exit なので、切り替えの後に機械語の仮定は残らない。

## 8. 終わり方と検出

- **main が終わる**: `at_exit` → ほかの Thread を全部 kill して、`ensure` が終わるまで待つ → IO を書き出す。
- **deadlock**: 走れる Thread が無く、待っている blop に fd も期限も無く、`Kernel#sleep`（期限なし）の Thread も無いとき、main に `fatal`（`No live threads left. Deadlock?`）。本文に全 Thread の「何を待っているか」を並べる。
- `Process.detach` は `Process::Waiter`（Thread）を返す。`Open3`・`Timeout` は標準ライブラリのまま動かす。

## 9. 試験

- `GARUBY_THREAD_STRESS=<seed>`: 検査の所ごとに、乱数で切り替える（相手も乱数で選ぶ）。`GARUBY_INT_STRESS` と同じく、interpreter の検査はいつも遅い道を通る。
- CRuby の `test/ruby/test_thread*.rb` は `tools/upstream/mini_unit.rb`（test/unit の小さい代わり）で流す。
- `tools/threadfuzz`: Thread の数 × Queue / Mutex / ConditionVariable / sleep / raise / kill / ensure / Fiber の組を作り、不変条件（更新が失われない・`ensure` が 1 回ずつ・全部終わる）を見る。止まったものは deadlock の検出が、誰が何を待っているかを出す。
