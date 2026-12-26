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
| 組み込み（garuby 自身の Ruby、`<internal:…>`） | **切り替える**（loop の途中でも。`(1..).lazy.select { false }.first(1)` のように終わらないものがあり、CRuby でも切れる）。ただし下の表の method は、自分・引数・共有の表を何歩かに分けて書き換えるので、途中では切り替えない |
| core の一部の読み込み中 | 切り替えない |
| GC・`dmark`・`dfree` | 検査が無い |
| C 拡張 | C のコードの途中では起きない（timer の signal も届かない: 4）。C が Ruby を呼んだ先と `rb_thread_check_ints` では起きる（CRuby と同じ）。C の frame は、その Thread の native stack に残る。`rb_thread_call_without_gvl` は今までどおりその場で呼ぶので、待つ間は全 Thread が止まる |
| `Mutex` を持っている | 切り替える（ほかの Thread は `lock` で待つ） |
| `trap` の handler | 切り替える。別の signal は、その handler が終わるまで待つ（印は context ごと: `Ctx::held`） |
| 例外・`throw` が飛んでいる途中 | 検査が無い。止まった所で見る |

### 途中で切り替えない method

`thread.rs` の `holds`。CRuby では C の関数で、ほかの Thread から途中が見えないもの。利用者のブロックを受けて呼ばれたときは切り替える（CRuby でもブロックの中で切り替わる）。いちばん上から、利用者の最初の frame までの間に、1 つでもあれば切り替えない。

| file | method | 途中で見えて困るもの |
|---|---|---|
| `thread`・`monitor`・`ractor`・`objspace` | 全部 | Thread 自身の表、弱い表の「探す」と「入れる」の間 |
| `stringio`・`strscan`・`argf` | 全部 | 位置と中身 |
| `env` | 全部 | 環境変数の写しと本物 |
| `encoding`・`process` | 全部 | 変換器の状態、開いた fd（途中の例外で漏れる） |
| `set` | `initialize`・`initialize_copy`・`add?`・`delete?`・`replace`・`merge`・`subtract`・`reset`・`compare_by_identity`・`__flatten_from`・`!` で終わるもの | 中の Hash |
| `set` | `hash` | 再帰の印が ivar にあり、別の Thread の `hash` が 0 になる |
| `dirext` | `chdir`・`each`・`children`・`read`・`pos=`・`seek`・`rewind`・`close` | 読む位置、`chdir` の深さ |
| `enumx` | `feed`・`rewind`・`initialize_copy` | 外部反復の状態。`next`・`peek` には付けない（Fiber の resume / yield は検査の点。CRuby でも 1 つの Enumerator を 2 つの Thread で `next` すると FiberError） |
| `timeext` | `utc`・`localtime`・`__civil` | 時差と暦の写し |
| その他（Array・Hash・String） | `!` で終わるもの、`[]=`・`insert`・`replace`・`update`・`delete_if`・`keep_if` | 受け手（`replace(reverse)` の読みと書きの間、`clear` の後） |

- 切り替えられなかったら、続く検査 100 回でも見る（短い method はその間に終わる。1 ms 後だけだと、`loop { h.update(x) }` では毎回同じ所に当たる）。それでも駄目なら 1 ms 後から同じことを繰り返す。
- **最後の守り**: それが 200 回（持ち時間の 2 倍、約 200 ms）続いたら、印があっても切り替える（`Set.new([1].cycle)`）。core の一部の読み込み中だけは例外。

## 4. 時間切れ

- timer は `timer_create`。鳴ると**専用の native thread**（`sigwait` で眠るだけ）が受け、interpreter の thread に `SIGVTALRM` を送る（CRuby が自分用に取っている signal。`trap` は断る）。handler は interpreter の thread で走り、`interrupt::tick` が印を立てて arm するだけ。signal と同じく、もともとある検査が失敗する形なので、通常の道に命令は増えない。子 process には timer も handler も残らない（tests/rb/thread_child.rb）。
- **C 拡張の中には送らない**: `nanosleep`・`poll`・`select`・`usleep`・`sem_timedwait` は、`SA_RESTART` でも signal で `EINTR` になる（CRuby では timer が別の native thread なのでならない）。C に入る所と出る所（C が Ruby を呼び返す所も）で `signal_os::PLACE` を移し、C の中で鳴ったら「遅れ」（`Late`）にだけして、戻ったときに `tick` する。送る途中（`Sent`）に C に入ろうとしたら、届くまで待つ。移り方は 4 つの純粋な関数（`handover.rs`: `fired`・`enter`・`leave`・`arrived`）で、どれも 1 回の compare-and-swap の loop で移る。timer を作る前は flag を 1 つ読むだけ。C の呼び出しごとに `pthread_sigmask` や `timer_settime` を呼ぶ形は、system call が毎回 2〜4 回要るので取らなかった。C の外の `read`・`flock` などは `SA_RESTART` で続く。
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

## 9. 待ち直す loop

起きた理由は 1 つとは限らないので、どの loop も「待っていたもの」から順に全部見直す。

| loop | 済んだか | 割り込み | 期限 | ほかに見直すもの |
|---|---|---|---|---|
| `park`（blop.rs、全部の待ちの底） | `slab.done`。`Timer`・`Poll` では割り込みが先 | `came`・`int_waits`。handler の後は done から | slab が `ETIMEDOUT` にする | `hard` なら割り込みを見ない |
| `blop_until`（`Process.wait` など） | 毎回 `f` に聞く | 同じ。`f` が先 | 無い | — |
| `io_hold` | 読み手 / 書き手の欄が空か自分 | `wait_on` の Err | 毎回 `timeout` から | **`closer`**（ほかの Thread が閉じている → IOError）、IO が閉じたか |
| `io_fill_held`・`io_flush_held`・`io_write_held` | 動いた byte 数 | `EINTR` → buffer を戻してから `io_ints`（閉じたかも見る） | `ETIMEDOUT` | 次の操作を出す前に毎回 **`closer`**: 閉じる側の cancel は、出ている操作しか終わらせない |
| `io_close` | 読み手も書き手も居なくなった | `left` が Err → 開いたまま戻る | 無い | 先に別の `closer` が居れば何もしない。待った後に閉じていれば終わり |
| `lock` | `try_lock` | Err | 無い | 持ち主が自分か、同じ Thread の別の fiber か、もう居ない Thread か（`try_lock`） |
| `lock_sleep`・`ConditionVariable#wait` の取り直し | `lock` と同じ | `hard`: 取れるまで見ない | 取り直しには無い | 待つ前に `signal` が来ていたか |
| `Queue#pop`・`SizedQueue#push` | 長さ | Err（起こされていたら次の人へ回す） | `end` | `close` されたか |
| `thread_join` | 相手が居ない | Err | `deadline`（割り込みを見てから、もう一度 相手） | — |
| `wait_for_load`（`require`・`autoload`） | `find` をやり直す | Err | 無い | 読み込みが失敗していれば自分が読む |
| `threads_end`（main の終わり） | `live == 1` | Err なら kill からやり直す | 1 秒ごと | `ensure` が作った Thread にも kill |
| `thread_next`（走れる Thread が無い） | 実行の列 | signal → main を起こす。`disarm` の後にもう一度 signal | pump の中 | tick は `forget_tick`、deadlock |
| `pass_on`（timer の thread） | — | — | `sigwait` | 相手が Ruby か C か |

## 10. 印の表と番犬

止まる不具合は 6 回とも、印を「立てる・見る・消す」の順の取り違えだった。**決まり: 印を消したら、消す前に立っていたものを全部、Ruby のコードが走り出す前に見直す。見ないうちに走らせるなら、立て直す。**

| 印 | 立てる | 消す | 消した後に見直す | 忘れると |
|---|---|---|---|---|
| `came`（`PENDING`）と arm（`SMALL`・`OPS`・`jit_limit`・`flag`） | signal の handler（`arrived`・`tick`）、`poke` | `disarm`: `ints_at` と `thread_next` だけ | `COUNT`・`TICK`・積まれた割り込み・finalizer・走れる Thread。`disarm` 自身が、消す間に来たものを `again` で見る | 検査が来ない。機械語の loop も抜けない |
| `COUNT`（signal の数） | `arrived` | `take`（main が 1 つずつ） | handler を呼ぶ前に `show_tick`。`hold(false)` が残りを見て arm する | handler が走らない |
| `TICK` | `tick`（timer の handler、`leave_c`、断られた切り替えの再試行） | `forget_tick` だけ（`tick_at` と一緒に消す） | fd と期限（`Blop::look`）、`drain_woken`、持ち時間、最後に `thread_timer` で次を仕掛ける | 見ないまま別の Thread に移ると、二度と切り替わらない（12-25、signal と同時に来た tick） |
| `tick_at`（timer の予定） | `thread_tick_at` | `forget_tick`（鳴ったとき） | — | 残ると、次を仕掛けない（12-25） |
| `held`（handler の中。context ごと） | `hold(true)` | `hold(false)` | `COUNT` | ほかの signal が待ち続ける |
| `tries`・`held`・`again`（断られた切り替え） | `thread_ints` | 切り替えたか割り込みを届けたとき（`again` は次の検査で） | — | `held` を早く消すと 200 ms の守りが効かない。`again` の代わりに `tries` を見ると、fd を誰も見ない（12-25） |
| `ints`（ほかの Thread が送ったもの） | `thread_send`（相手が待っていれば起こす。自分なら `poke`） | `thread_deliver` | 残りがあれば `int_again`。`hard`・finalizer・mask を抜けるときも `int_again`。切り替えた先で残っていれば `poke` | 届かない |
| `due`（finalizer） | 回収の終わり（`poke`） | `run_finalizers` | `show_tick`、終わったら `int_again`。`thread_next` の `disarm` の後は、そこでは走らせられない（どの Thread も動いていない）ので、次に動く Thread が `int_resumed` で `poke` する | 次の回収まで走らない（12-25 まで） |
| blop の完了（`Slab::complete` → `woken`） | `look`・`pump`・`wake_at`・cancel | `drain_woken` → `thread_wake` | `park` が `done` から見直す | 済んだのに眠る |
| `PLACE`（C の中か） | `enter_c`、timer の thread（`Sent`・`Late`） | `leave_c`、`on_timer` | `Late` なら `tick` | C の間に鳴った tick が消える |

### 見る所と変える所が分かれている形

6 件目（12-25、最後の review）は、timer の thread が `PLACE` を「RUBY なら SENT」「IN_C なら LATE」と 2 回に分けて試し、その間に C が戻ると両方外れて tick を捨てていた。同じ形を全部挙げる。「誰が挟まるか」は、別の native thread か、同じ thread の signal の handler。

| 所 | 分かれているもの | 間に挟まるもの | 扱い |
|---|---|---|---|
| `PLACE`（`handover.rs`） | 今の値と次の値 | もう一方の thread、handler | **1 つの値にまとめた**。どの移り方も compare-and-swap の loop |
| `on_timer` | `tick` と `PLACE.arrived` | timer の thread の `fired` | `Sent` のままなので送らないが、`TICK` はもう立っていて、まだ誰も見ていない。失われない |
| `leave_c` | `PLACE.leave` と `tick` | timer の thread、handler | `tick` は印を立てるだけなので、順が入れ替わっても重なっても同じ |
| `enter_c`・`leave_c` | `TIMED` と `PLACE` | 無い（書くのも読むのも interpreter の thread） | timer を作るのは C が呼んだ Ruby の中のこともある。その C へ戻るときに `enter` する |
| `disarm` | `came` を下ろすのと、`COUNT`・`TICK` を見るの | handler | 下ろした後に見る。下ろす前に来たものも、後に来たものも見える |
| `thread_next` | `signals` を見るのと `disarm` | handler | `disarm` の後にもう一度 `signals` |
| `keep_came`（起動時、`GARUBY_*_STRESS`） | `came` を読むのと書くの | handler | 書いた後に `COUNT` と `TICK` を見て `poke`（12-25 まで無かった。stress の mode の起動時だけ） |
| `arrived`（signal）と `hold` | `HELD` と `came` | handler（`hold` の途中） | `hold(false)` は `HELD` を下ろしてから `COUNT` を見る |
| `take` | `COUNT` を探すのと減らすの | handler（増やすだけ） | 減らすのは interpreter の thread だけ |
| `set_jit_limit` | `limit` を書くのと `came` | handler | 書いた後に `came` を見る |
| `signal_os::poll` | `came` と眠るの | handler | 見る前に signal を止め、`ppoll` が開ける |
| `Worker`（blop.rs） | `stop` を見るのと system call に入るの | `cancel` | `cancel` は、終わるまで 1 ms ごとに kick をくり返す |
| 待ち手の登録と操作を作るの（`wait_on`） | `waiter()` と `wait_by` | 別の Thread の wake（検査で切り替わる） | `wait_by` が、もう起こされていれば、その場で完了にする |
| `timer_settime` と `tick_at` | 前の予定が、仕掛け直す間に鳴る | timer の thread | 早い tick が 1 つ余分に来るだけ。`tick_at` を消して `thread_timer` が仕掛け直す |
| 番犬（`Watch::observe`） | `RUNNABLE`・`TICK_AT`・`TURNS` | interpreter の thread | 1 回では決めない。`TURNS` が同じまま CPU 時間で 300 ms たって初めて言う |

`handover.rs` の unit test は、この組（timer の thread、kernel の timer、handler、signal、検査、`thread_next`、C の出入り）の 1 手ずつの全部の順を列挙する（302 状態）。「誰にも次の手が無いのに、予定が残り、印が下りている」「signal があるのに印が下りている」「C の中で handler が走る」が無いことを見る。上の 6 件目と、`TICK` を隠した形・`tick_at` を残した形・`thread_next` が見直さない形・`enter` が待たない形も書いてあり、どれも見つかることを同じ試験で確かめる。`PLACE` の移り方は本体と同じ関数を使うが、検査と `thread_next` の順は試験の中に写したものなので、`thread_ints`・`thread_next` の順を変えたら試験も直す。

**番犬**（`watch.rs`）: `GARUBY_THREAD_WATCH=1` で、検査 build ではいつも。見つけたら全部の印と全 Thread の様子を書いて、status 99 で終わる。

- **誰も印を見ない**: 走れる Thread がほかに居るか、timer の予定が過ぎているのに、`came` が下りていて、interpreter の thread が自分の CPU 時間で 300 ms 使っても、検査も切り替えも起きない。検査が来ないのだから、VM の中からは見えない。timer の native thread が 50 ms ごとに外から見て、signal で検査を起こして聞く。CPU 時間で測るので、機械が混んでいても誤らない。
- **済んだのに眠る**: 待っている Thread のいちばん内側の blop が完了している（pump で眠る前と、tick の検査で見る）。
- **fd を見ない**: `Blop::look` を通らない tick が 200 回を超え、最後に見てから 1 秒たった。
- **切り替わらない**: ほかに走れる Thread が居るまま tick が 60,000 回（鳴らし直しは 50 μs ごとなので、約 3 秒）。
- C の中に居るときも見る: 正しく渡っていれば `Late` になっているので、`InC` のまま予定が過ぎていれば失われている。
- timer を作る前（待つ Thread だけで、誰も計算していないとき）は、外からの見張りが無い。
- 効くことは、印を 1 つずつ壊した build で確かめた（`show_tick` を抜く、`tick_at` を残す、`look` を飛ばす、起こすのを落とす、時間切れを見ない。5 つとも見つかり、壊さなければ何も言わない）。

## 11. 試験

- `GARUBY_THREAD_STRESS=<seed>`: 検査の所ごとに、乱数で切り替える（相手も乱数で選ぶ）。`GARUBY_INT_STRESS` と同じく、interpreter の検査はいつも遅い道を通る。
- CRuby の `test/ruby/test_thread*.rb` は `tools/upstream/mini_unit.rb`（test/unit の小さい代わり）で流す。
- `tools/threadfuzz`: Thread の数 × Queue / Mutex / ConditionVariable / sleep / raise / kill / ensure / Fiber の組を作り、不変条件（更新が失われない・`ensure` が 1 回ずつ・全部終わる）を見る。止まったものは deadlock の検出が、誰が何を待っているかを出す。素の mode（stress の env なし）も必ず流す: tick の失い方は、検査が多い mode では見えない（41b1309 の review）。`--spin` は、終わらない計算の Thread を全部の program に入れる。
