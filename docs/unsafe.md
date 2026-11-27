# garuby: `unsafe` の台帳

決まり（CLAUDE.md「安全性の指標」）: `unsafe` は最小限。増やすときは 1 つずつ、**場所・なぜ要るか・safe な代わりの案とその代償**をここに書く。lead はマージのたびに `grep -rn unsafe crates/*/src` の数とこの表を照らす。

形は saruby の `docs/unsafe_catalog.md`（1.3「Per site group」）に合わせた。「代償」の **M** は測った値、**A** は見込み（未計測）、**—** は safe Rust に代わりが無いもの。

## 1. 数（2026-11-27、fiber-1）

`grep -rn unsafe crates/*/src` の行のうち、`deny` / `forbid` / `allow` の属性とコメントを除いた `unsafe` のキーワード:

| ファイル | キーワード | 操作 | 何 |
|---|---:|---:|---|
| `crates/garuby/src/prism.rs` | 2 | 2 | prism（C）の FFI。fiber-1 より前からある |
| `crates/garuby/src/fiber_os.rs` | 11 | 10 | Fiber の機械スタックと切り替え（下の 2 章） |
| `crates/bassan` | 0 | 0 | `#![forbid(unsafe_code)]` |
| ほかの garuby のファイル | 0 | 0 | `lib.rs` の `#![deny(unsafe_code)]`。`allow` は `prism` と `fiber_os` の 2 モジュールだけ |

キーワードが操作より 1 つ多いのは、naked 関数 `switch_stack` が `#[unsafe(naked)]` と `unsafe extern "C" fn` の 2 つを持つため。

## 2. Fiber: 機械スタックと切り替え（`fiber_os.rs`）

設計は docs/frames.md 8 章（saruby 式: Fiber ごとに機械スタックを持ち、切り替えで `rsp` を入れ替える）。`fiber.rs`（Fiber の意味論）・`vm.rs` は safe のままで、`fiber_os.rs` の safe な口（`Stack::new` / `Stack::thread` / `Stack::top` / `switch` と trait `Host`）だけを使う。

番号はコードのコメント（`// unsafe N:`）と同じ。

| # | 場所 | 操作 | なぜ safe Rust で書けないか | safe な代わりの案 | 代償 |
|---:|---|---|---|---|---|
| 1 | `unsafe extern "C" { mmap, munmap, mprotect, madvise }` | libc の宣言 | 外部関数の宣言は 2024 edition で `unsafe extern` | `libc` / `rustix` crate を使う | A: `unsafe` が crate の中に移るだけで無くならない。依存が 1 つ増える |
| 2 | `Stack::new` の `mmap` | 16 MiB + ガード 1 ページを `MAP_NORESERVE` で確保 | FFI。生のメモリ | `Vec<u8>` をスタックにする | A: ガードページが置けない（溢れが隣のヒープを壊す = 検出できない）。`Vec` は確保時に全ページを予約する（saruby の前の作りは 500 本の Fiber で RSS 1.36 GB: `~/ruby/src/trials/2026-11-21-saruby-fiber`。garuby では測っていない） |
| 3 | `Stack::new` の `mprotect` | 最下位のページを `PROT_NONE` に（ガード） | FFI | 無し（ガードを諦める） | A: 機械スタックの溢れが SIGSEGV にならず、下のメモリを黙って壊す |
| 4 | `unmap` の `munmap` | pool が一杯の時と `mprotect` の失敗の時に写像を返す | FFI。まだ使われている写像を返すと未定義動作 | 返さない（pool に無制限に残す） | A: 仮想メモリと写像の数（`vm.max_map_count`）が Fiber の最大同時数で残り続ける |
| 5 | `Stack::new` の `copy_nonoverlapping` | 新しいスタックの一番上の 64 バイトに、最初の `switch_stack` が pop する 8 語（callee-saved 6、戻り先 `fiber_start`、0）を書く | Rust のオブジェクトではないメモリへの生ポインタの書き込み | — | — |
| 6 | `Drop for Stack` の `madvise(MADV_DONTNEED)` | pool に戻すスタックの、上の 64 KiB を除くページを返す | FFI。使用中のページに行うと中身が消える | 行わない | A: 一度深く使ったスタックのページが pool の中で resident のまま残る（最大 64 本 × 16 MiB） |
| 7 | `switch_stack`（naked asm。`#[unsafe(naked)]` と `unsafe extern "C" fn`） | callee-saved の 6 レジスタを push、`rsp` を `*save` に保存、`rsp` を入れ替え、6 つを pop、`ret` | 機械スタックの切り替えは Rust の抽象機械の外。naked 関数と asm は定義から `unsafe` | (1) Fiber ごとに OS のスレッドを持ち、受け渡しで切り替える（std だけで書ける）(2) Rust から VM を呼び直さない作りにして VM の列の入れ替えだけにする（docs/todo.md「夢の選択肢」） | A: (1) は切り替え 1 回が futex の wake + sleep（µs の桁の見込み、未計測）。Optcarrot は 1 フレームに約 89 往復する（docs/frames.md 8）。`Vm` を `Send` にする必要もある。(2) は block や callback を呼ぶ builtin をすべて Ruby か継続渡しで書き直す（docs/frames.md 8.5 の (b)、user の判断で採らなかった） |
| 8 | `fiber_start`（naked asm。`#[unsafe(naked)]`） | 新しいスタックへの最初の `ret` の行き先。`rax`（host）を第 1 引数にし、`rsp` を 16 に揃えて `r12`（`enter::<H>`）を呼ぶ | 同上（呼び出し規約どおりのフレームがまだ無い所から始める） | 7 と同じ | 7 と同じ |
| 9 | `enter::<H>` の `&mut *(host as *mut H)` | Fiber の機械スタックの上の最初のフレームが host（`Vm`）の `&mut` を得る | 生ポインタの参照外し。切り替えを呼んだ側（中断中）が同じ `Vm` の `&mut` を持ったままなので、同じものへの 2 つ目の `&mut` になる | Fiber ごとに別の `Vm` 相当を持つ（saruby の `Ctx` の `Box`）、または `Rc<RefCell<Vm>>` | A: garuby の `Vm` は 1 つで、ヒープ・クラス・メソッド表を全 Fiber が共有する。分けるなら共有部分を別の所有に移す大きな作り替えになる。`RefCell` は中断中の側が借用を持ったままなので、実行時の借用検査が必ず失敗する（使えない） |
| 10 | `switch` の `switch_stack(save, to_sp, host)` の呼び出し | 切り替えそのもの | `unsafe fn` の呼び出し。`to_sp` が「まだ写像されているスタックの上の、1 度だけ使う、`switch_stack` か `Stack::new` が作った値」でなければ未定義動作 | 7 と同じ | 7 と同じ |

saruby（Fiber 関係 23）から持ち込まなかったもの（docs/frames.md 8.2）: 中断中の機械スタックの ambiguous な走査（1）、nil を読むファイルを `mmap` した値スタック（6）、`Token::mint` と Fiber ごとの `Ctx` の `Box`（4）。値と例外の受け渡しをレジスタではなく `Vm` のフィールドでするので、`Value::from_raw` も無い。

### 2.1 safe な口が守らせていること / 守らせていないこと

`switch` は safe な関数にしてある（`fiber.rs` に `unsafe` を置かないため）。その代わり、未定義動作になりうる使い方を `fiber_os.rs` の中で検査して panic にする:

- **`to` のスタックに中断中のコードがあること**: `Stack::sp`（非公開）が 0 でない時だけ切り替え、使う時に 0 にする（1 度だけ使う）。`sp` を作れるのは `Stack::new`（最初のフレーム）と `switch_stack`（保存）だけ。写像は `Stack` が持つので、`sp` がある間は写像もある。
- **`from` がいま走っているスタックであること**: thread-local の `RUNNING`（走っているスタックの写像）と比べる。違うスタックに `rsp` を保存すると、そのスタックの `Stack` が drop された後に戻ることになる。
- **走っているスタックを unmap しないこと**: `Drop` が `RUNNING` と比べ、走っているものは返さない（漏らす）。
- **host が同じで、動いていないこと**: `Stack` は最初に切り替えた host のアドレスを覚え、別のアドレスの host からの切り替えを断る（中断中のフレームは、そのアドレスの `&mut H` を持っている）。型は `Stack<H>` の型引数で揃える。

検査していない（`Vm` の側の決まりとして守る）こと:

1. **文脈は 1 度に 1 つしか走らない**（saruby の H2 と同じ形）: 中断中の Rust のフレームは `&mut Vm` を持ったまま止まっている。戻ってきた後、切り替えの前に `Vm` から読んだ参照や値を使わない。これは docs/gc.md の「割り当て・呼び出しをまたいでヒープ値を Rust の変数に持たない」と同じ形の決まりで、`&mut self` を取る `switch` の呼び出しをまたいで `Vm` の中への借用を持てないことは借用検査が保証する（`fiber_os::switch(self, ..)` が `&mut Vm` を取るので）。
2. **host を drop した後に、そのスタックへ切り替えない**: `Stack` は host（`Vm::fibers`）が持つので、host と一緒に drop される。取り出して別の host の同じアドレスに置き直すような使い方はしない。
3. **中断中のスタックを drop すると、その上の Rust の値は drop されない**（漏れる。未定義動作ではない）。終わっていない Fiber を捨てる時に起こる（docs/frames.md 8.3）。
4. **`fiber_main` は戻らない**（型 `-> !`）。終わった Fiber に切り替えると、最後の `switch` の次の `unreachable!` で panic し、`extern "C"` の境目で abort する。
5. x87 の制御語と MXCSR は切り替えで保存しない（System V では callee-saved。garuby はどちらも変えない）。

### 2.2 確かめたこと

- `fiber_os.rs` の単体テスト（`cargo test -p garuby --lib fiber_os`）: 2 つのスタックの間の往復（新しいスタックの上で 1,000 段の再帰をして下のページに触れる）、drop したスタックの写像が pool から使い回されること、走っていないスタックからの切り替えと走っているスタックへの切り替えが panic になること。
- Miri では流していない（naked asm と `mmap` は Miri の外）。
- Fiber のテスト（`tests/rb/fiber*.rb`、`tests/error/fiber_*.rb`）と、切り替えの費用・メモリの値は docs/frames.md 8.7。safe な口の検査（`RUNNING` の thread-local の読み書き、`assert!` 3 つ）は切り替え 1 回ごとに走る。その費用だけを分けては測っていない（`fiber_os::switch` は `fiber_switch_raw` に inline されていて、`perf record` で `fiber_switch_raw` 全体が往復の 10 %）。
