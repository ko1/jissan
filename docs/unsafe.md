# garuby: `unsafe` の台帳

決まり（CLAUDE.md「安全性の指標」）: `unsafe` は最小限。増やすときは 1 つずつ、**場所・なぜ要るか・safe な代わりの案とその代償**をここに書く。lead はマージのたびに `grep -rn unsafe crates/*/src` の数とこの表を照らす。

形は saruby の `docs/unsafe_catalog.md`（1.3「Per site group」）に合わせた。「代償」の **M** は測った値、**A** は見込み（未計測）、**—** は safe Rust に代わりが無いもの。

## 1. 数（2026-11-27 fiber-1、2026-12-22 jit-s1 で `crates/jissan` を追加）

`grep -rn unsafe crates/*/src` の行のうち、`deny` / `forbid` / `allow` の属性とコメントを除いた `unsafe` のキーワード:

| ファイル | キーワード | 操作 | 何 |
|---|---:|---:|---|
| `crates/garuby/src/prism.rs` | 2 | 2 | prism（C）の FFI。fiber-1 より前からある |
| `crates/garuby/src/fiber_os.rs` | 11 | 10 | Fiber の機械スタックと切り替え（下の 2 章） |
| `crates/bassan` | 0 | 0 | `#![forbid(unsafe_code)]` |
| ほかの garuby のファイル | 0 | 0 | `lib.rs` の `#![deny(unsafe_code)]`。`allow` は `prism` と `fiber_os` の 2 モジュールだけ |
| `crates/jissan/src/mem.rs` | 7 | 6 | JIT の実行可能メモリと生成コードへの入口（下の 3 章） |
| ほかの jissan のファイル | 0 | 0 | `lib.rs` の `#![deny(unsafe_code)]`。`allow` は `mem` の 1 モジュールだけ。TOSSAN（LIR）・検証器・レジスタ割り付け・アセンブラ・emitter は safe |

キーワードが操作より 1 つ多いのは、naked 関数 `switch_stack` が `#[unsafe(naked)]` と `unsafe extern "C" fn` の 2 つを持つため。

jissan でキーワードが操作より 1 つ多いのは、`CodeMem::enter` が `pub unsafe fn` と中の `unsafe { }` の 2 つを持つため。

`grep -rn unsafe crates/*/src | wc -l`（属性とコメントの行も数える、lead がマージのたびに比べる数）: jit-s1 の前 29 → 後 38（+9 = `mem.rs` のキーワード 7 行 + `lib.rs` の `deny` と `allow` の 2 行）。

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

## 3. JIT: 実行可能メモリと生成コードへの入口（`crates/jissan/src/mem.rs`）

設計は docs/jit.md 4.6・4.7。jissan のほかのファイル（`tossan.rs`・`verify.rs`・`regalloc.rs`・`x64/asm.rs`・`x64/emit.rs`・`jit.rs`）は safe で、アセンブラは `Vec<u8>` にバイトを書くだけ。`mem.rs` の口は `CodeMem::new` / `install` / `patch`（safe）と `enter`（`unsafe fn`）。

番号は docs/jit.md 4.6 の表（J1 = 写像、J2 = コードの書き込み、J3 = 生成コードの呼び出し）に合わせ、コードのコメント（`// J1a:` など）と同じ。J4（helper の `&mut *vm`）と J5（`Vec` の並びの probe）は garuby の側で、段階 2・4 で足す。

| # | 場所 | 操作 | なぜ safe Rust で書けないか | safe な代わりの案 | 代償 |
|---|---|---|---|---|---|
| J1a | `unsafe extern "C" { mmap, mprotect, munmap }` | libc の宣言 | 外部関数の宣言は 2024 edition で `unsafe extern`（`fiber_os.rs` の 1 と同じ形。std が libc に link しているので依存は増えない） | `libc` / `rustix` crate を使う | A: `unsafe` が crate の中に移るだけで無くならない。依存が 1 つ増える |
| J1b | `CodeMem::new` の `mmap` | コード領域（既定 64 MiB）のアドレス空間を `PROT_NONE`・`MAP_NORESERVE` で予約 | FFI。実行可能にできるメモリは Rust のオブジェクトではない | 無し（TOSSAN を解釈実行するなら JIT ではない） | — |
| J1c | `CodeMem::protect` の `mprotect` | 書く間だけ read+write、それ以外は read+execute（同時に書けて実行できるページは無い） | FFI。走っているコードのページの保護を変える | 最初から read+write+execute で写像して `mprotect` を無くす | A: W^X が無くなる（生成コードの領域への書き込みがそのまま任意コードの実行になる）。SELinux などで RWX の写像を断る環境では動かない |
| J1d | `Drop for CodeMem` の `munmap` | 領域を返す | FFI。まだ走っているコードの写像を返すと未定義動作 | 返さない（漏らす） | A: `Jit` を作るたびに 64 MiB のアドレス空間が残る（garuby は 1 つしか作らないので実害は小さい。テストは 20 個ほど作る） |
| J2 | `CodeMem::write` の `copy_nonoverlapping` | 生成したバイト列を領域に写す。`install`（追記）と `patch`（patch point・jump の書き換え）の両方がここを通る | Rust のオブジェクトではないメモリへの生ポインタの書き込み | — | — |
| J3 | `CodeMem::enter`（`pub unsafe fn` と中の `transmute` + 呼び出し） | 領域の先頭の trampoline を `extern "sysv64" fn(usize, usize, usize, usize) -> u64` として呼ぶ。trampoline は `rbx` `r12` `r13` を保存して 3 つの固定レジスタに置き、本体を `call` する | Rust がコンパイルしていないコードの呼び出し。生成コードが何をするかは Rust の検査の外（docs/jit.md 4.6 の 1〜5） | — | — |

docs/jit.md 4.6 の表との違い: J3 は `garuby::jit::enter` に置く予定だったが、jissan のテストが生成コードを走らせるのに要るので `jissan::mem` に置いた（garuby の側は `unsafe { jit.mem().enter(..) }` の 1 か所になる見込み）。`enter` は `unsafe fn` のままにした: TOSSAN は任意のアドレスへの `store` を書けるので、safe な口にすると safe なコードだけでメモリを壊せる。

### 3.1 `mem.rs` が守らせていること / 守らせていないこと

検査している:

- **領域の外に書かない**: `install` は残りの大きさを見て `MemError::Full` を返し、`patch` は「書き込み済みの範囲の中」でなければ `MemError::Range` を返す（`protect` と `write` は `assert!` でも見る）。
- **`enter` の行き先が領域の中**: `body` が書き込み済みの範囲に無ければ panic。
- **W^X**: 書く前に read+write、書いた後に read+execute。書き込みの途中で失敗したページは実行できないまま残る。

検査していない（呼ぶ側の決まり）:

1. **`enter` の `body` は emitter が作った本体の先頭で、3 語はそのコードが期待するもの**（`unsafe fn` の契約）。
2. **`patch` で書き換える所を、いま実行中のフレームが途中まで実行していない**: patch point は 5 バイトの 1 命令で、丸ごと `jmp rel32` に置き換える。1 スレッドで、書き換えは生成コードが helper を呼んでいる間か、生成コードの外でしか起こらない。
3. **書き込みの間、そのページの生成コードは実行できない**: helper から `install` / `patch` を呼ぶのはよい（戻る前に read+execute に戻る）。別スレッドが同じページを実行していると落ちる（garuby は 1 スレッド）。
4. **`CodeMem` を drop した後に、そのコードへ入らない・戻らない**: アドレスは `usize` で渡しているので借用検査は効かない。
5. 定数（`PROT_*`・`MAP_*`・ページ 4096）は Linux x86-64 のもの。`mem` と `jit` は `cfg(all(target_os = "linux", target_arch = "x86_64"))` の下にある。

### 3.2 確かめたこと

- `cargo test -p jissan`: 手で組んだ TOSSAN を走らせるテスト（`tests/run.rs`）、乱数で作った TOSSAN を参照評価器と比べるテスト（`tests/random.rs`、1,200 本 × 入力 4 組）が、どれもこの `mem.rs` を通る。`patch` の前後（`patched_jump`）、領域が一杯になった時の `Full`、範囲外の `patch` の `Range`（`code_memory`・`patched_jump`）。
- テストの側の `unsafe` は `tests/support/mod.rs` の `enter` の呼び出し 1 か所（`crates/*/src` の外なので上の数には入らない）。helper は `World` を thread-local に持ち、生ポインタを参照外ししない。
- Miri では流していない（`mmap` と機械語は Miri の外）。
