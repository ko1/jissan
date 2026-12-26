# garuby: `unsafe` の台帳

決まり（CLAUDE.md「安全性の指標」）: `unsafe` は最小限。増やすときは 1 つずつ、**場所・なぜ要るか・safe な代わりの案とその代償**をここに書く。lead はマージのたびに `grep -rn unsafe crates/*/src` の数とこの表を照らす。

形は saruby の `docs/unsafe_catalog.md`（1.3「Per site group」）に合わせた。「代償」の **M** は測った値、**A** は見込み（未計測）、**—** は safe Rust に代わりが無いもの。

## 1. 数（2026-11-27 fiber-1、2026-12-22 jit-s1 で `crates/jissan`、heap1-newheap で `heap2/`、jit2-light で `jit/enter.rs` を追加）

`grep -rn unsafe crates/*/src` の行のうち、`deny` / `forbid` / `allow` の属性とコメントを除いた `unsafe` のキーワード:

| ファイル | キーワード | 操作 | 何 |
|---|---:|---:|---|
| `crates/garuby/src/prism.rs` | 2 | 2 | prism（C）の FFI。fiber-1 より前からある |
| `crates/garuby/src/fiber_os.rs` | 11 | 10 | Fiber の機械スタックと切り替え（下の 2 章） |
| `crates/garuby/src/heap/`（heap4-e の改名までは `heap2/`） | 21 | 22 | 生メモリの上のヒープ（下の 4 章。`mem.rs` 11、`object.rs` 10、`gc.rs`・`buf.rs`・`data.rs`・`config.rs`・`tests.rs` 0）。heap4-c（H1b の commit C）からインタプリタのヒープ（`Vm::heap`、docs/heap2.md 6.10） |
| `crates/bassan` | 0 | 0 | `#![forbid(unsafe_code)]` |
| `crates/garuby/src/jit/enter.rs` | 12 | 12 | JIT: 機械語の呼び出し 1（J3 の garuby 側）、機械語が呼ぶ入口の `&mut *vm` 8（J4a〜c と、jit3-calls の J4a'・J4g・J4h、jit3-builtin の J4i・J4j。J4j は macro `op_entries!` の中の 1 つで、展開すると入口 18 個）、side exit が保存したレジスタの slice 1（J4d）、frame の記録の生ポインタ 1（J4e）、frame stack の `set_len` 1（J4f。下の 3.3） |
| `crates/garuby/src/io_fd.rs` | 20 | 19 | IO の system call（下の 6 章、IO1〜IO14）。rails1d の 2 つ（`OwnedFd::from_raw_fd` と `mkfifo`）を作り直した |
| `crates/garuby/src/cext/ffi.rs` | 15 | 15 | C 拡張の互換層と C の境目（下の 7 章、cext-1） |
| ほかの garuby のファイル | 0 | 0 | `lib.rs` の `#![deny(unsafe_code)]`。`allow` は `prism`・`fiber_os`・`signal_os`・`heap`（heap4-e までは `heap2`）・`io_fd` と `jit::enter`（`jit/mod.rs` の宣言）、`cext::ffi`（`cext/mod.rs` の宣言）の 7 モジュールだけ。KASSAN・builder・lowering・helper の本体（`jit/rt.rs`）は safe |
| `crates/jissan/src/mem.rs` | 9 | 6 | JIT の実行可能メモリと生成コードへの入口（下の 3 章） |
| `crates/garuby/src/signal_os.rs` | 21 | 19 | signal の登録・待ち・インタプリタが読む表（下の 5 章、int-1。io-2 が `KICK` の登録と `keeping`、thr-1 が Thread の timer を足した） |
| ほかの jissan のファイル | 0 | 0 | `lib.rs` の `#![deny(unsafe_code)]`。`allow` は `mem` の 1 モジュールだけ。TOSSAN（LIR）・検証器・レジスタ割り付け・アセンブラ・emitter は safe |

合計は 112 キーワード（thr-1 の後、`signal_os.rs` の +8: Thread の timer とその thread、`setsid`）。104（io-2 の後。`io_fd.rs` 20 と `signal_os.rs` の +3）。81（cext-1 の後。前は 66: int-1 の後の「65」は 1 つ数え落としていた。+15 は全部 `cext/ffi.rs`）。int-1 の前は 55 キーワード（garuby 46 + jissan 9）。fiber_os でキーワードが操作より 1 つ多いのは、naked 関数 `switch_stack` が `#[unsafe(naked)]` と `unsafe extern "C" fn` の 2 つを持つため。heap で操作が 1 つ多いのは、#6 が 1 つの block で `mprotect` と `madvise` を呼ぶため。

関門の `grep -rn unsafe crates/*/src | wc -l` は属性とコメントの行も数える: heap1-newheap の前 38（jit-s1 の後）→ 後 79（+41 = heap2 のキーワードの行 19 + `// unsafe N:` のコメント 19 + doc コメント 2〔`mod.rs`・`object.rs`〕+ `lib.rs` の `allow` 1）。

heap4-e（rooting の読み直し、`GARUBY_GC_STRESS_CALLS`、`heap2` → `heap` の改名）の前 102 → 後 102（`unsafe` は足していない。`Vm::collect_at_call` と `Heap::stress_calls` は safe）。

jissan でキーワードが操作より 3 つ多いのは、J3 が `pub unsafe fn call` とその中の `unsafe { }`、それを呼ぶ `pub unsafe fn enter` とその中の `unsafe { }` の 4 つを持つため（操作は trampoline の呼び出し 1 つ）。

jit2-light（段 2）の前 79 → 後 87（+8 = `jit/enter.rs` のキーワード 4 行と先頭の doc コメント 1 行、`jit/mod.rs` の `allow` 1 行、`mem.rs` の `call` の 2 行）。jit2-gate（段 2 の第 2 回）の後 88（+1 = `jit/enter.rs` の J4d）。jit3-calls（段 3 の呼び出し）の後 93（+5 = `jit/enter.rs` のキーワード 5 行: J4a'・J4e・J4f・J4g・J4h）。jit3-calls 束 3（1-store frame と再定義 guard の patch point）の後も 93（増減なし。J4e の場所が変わっただけ）。jit3-builtin（段 3 の束 4・5: op ごとの helper）の後 95（+2 = `jit/enter.rs` のキーワード 2 行: J4i・J4j）。

jit-inline（O6 の段 1〜3、docs/jit-inline.md 7）の前 102 → 後 102（`unsafe` は足していない。機械語から呼ぶ helper `jit_finish_clone` は `enter.rs` の `op_entries!` の行で、`unsafe` のキーワードは macro の中の既存の 1 つ〔J4j〕。生成コードが書く場所が 2 種増えた: clone の frame の register〔`rbx` からの固定 offset。`guard_room` が通った後の `Finish` の前だけで、初期化済みの範囲〕と `Vm` の固定 offset の計数〔`Jit::clone_runs`〕）。

jito3-float（O3 の段 3・4: block 引数の double、Fixnum と flonum の混合、docs/jit-opt.md 9）の前 102 → 後 102（`unsafe` は足していない。機械語から呼ぶ helper `jit_new_float` / `jit_new_float_top` は `enter.rs` の `op_entries!` の行で、`unsafe` のキーワードは macro の中の既存の 1 つ）。

jito3-float（O3 の段 1・2: exit が double を Float にする、docs/jit-opt.md 8）の前 102 → 後 102（`unsafe` は足していない。J4d の slice が 16 語長くなっただけで、長さは同じ `SAVED_WORDS` から来る。xmm の語は、その関数の stub に xmm の place が 1 つでもある時だけ tail が書く: 無い関数の exit の記録は xmm の語を読まない）。

heap3-checks（`heap2::config`、provenance、Miri）の前 87 → 後 87（キーワードは増減なし。#3・#17〜19 は整数ではなくポインタを受け取るようになった）。

heap4-a（H1b の commit A、docs/heap2.md 6.7）の前 95 → 後 101（+6 = `object.rs` のキーワード 2 行〔#20・#21〕と `// unsafe N:` のコメント 2 行、`data.rs` と `value.rs` の「docs/unsafe.md」を指すコメント各 1 行）。`heap2` の外は `#![deny(unsafe_code)]` のまま（`value.rs` に足した `from_addr` / `addr` は safe な関数）。

heap4-c（H1b の commit C・D）の前 101 → 後 102（+1 = `object.rs` の「docs/unsafe.md 4, #22」を指すコメント 1 行。`unsafe` のキーワードは増えていない）。commit C（ヒープの切り替え）は 101 のまま。D で足した検査なしの accessor は、新しい `unsafe` ブロックではなく既存の #12〜#15（`rd`・`wr`・`slice`・`slice_mut`）を呼ぶ safe な関数で、守らせていない決まりが 1 つ増えた（4.1 の 7、台帳では #22 と呼ぶ）。

`grep -rn unsafe crates/*/src | wc -l`（属性とコメントの行も数える、lead がマージのたびに比べる数）: jit-s1 の前 29 → 後 38（+9 = `mem.rs` のキーワード 7 行 + `lib.rs` の `deny` と `allow` の 2 行）。

cext-1（C 拡張の互換層、docs/cext.md）の前 102 → 後 135（+33 = `cext/ffi.rs` のキーワード 15 行・`// unsafe N:` のコメント 15 行・先頭の doc コメント 2 行、`cext/mod.rs` の `allow` 1 行）。`heap/` のキーワードは増えていない（handle の表 `handles.rs` は safe。中身を動かさない `string_pinned` は既存の #12〜#16 を呼ぶ）。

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

番号は docs/jit.md 4.6 の表（J1 = 写像、J2 = コードの書き込み、J3 = 生成コードの呼び出し）に合わせ、コードのコメント（`// J1a:` など）と同じ。J4（helper の `&mut *vm`）は garuby の側で段 2 に足した（3.3）。J5（`Vec` の並びの probe）は段 4。

| # | 場所 | 操作 | なぜ safe Rust で書けないか | safe な代わりの案 | 代償 |
|---|---|---|---|---|---|
| J1a | `unsafe extern "C" { mmap, mprotect, munmap }` | libc の宣言 | 外部関数の宣言は 2024 edition で `unsafe extern`（`fiber_os.rs` の 1 と同じ形。std が libc に link しているので依存は増えない） | `libc` / `rustix` crate を使う | A: `unsafe` が crate の中に移るだけで無くならない。依存が 1 つ増える |
| J1b | `CodeMem::new` の `mmap` | コード領域（既定 64 MiB）のアドレス空間を `PROT_NONE`・`MAP_NORESERVE` で予約 | FFI。実行可能にできるメモリは Rust のオブジェクトではない | 無し（TOSSAN を解釈実行するなら JIT ではない） | — |
| J1c | `CodeMem::protect` の `mprotect` | 書く間だけ read+write、それ以外は read+execute（同時に書けて実行できるページは無い） | FFI。走っているコードのページの保護を変える | 最初から read+write+execute で写像して `mprotect` を無くす | A: W^X が無くなる（生成コードの領域への書き込みがそのまま任意コードの実行になる）。SELinux などで RWX の写像を断る環境では動かない |
| J1d | `Drop for CodeMem` の `munmap` | 領域を返す | FFI。まだ走っているコードの写像を返すと未定義動作 | 返さない（漏らす） | A: `Jit` を作るたびに 64 MiB のアドレス空間が残る（garuby は 1 つしか作らないので実害は小さい。テストは 20 個ほど作る） |
| J2 | `CodeMem::write` の `copy_nonoverlapping` | 生成したバイト列を領域に写す。`install`（追記）と `patch`（patch point・jump の書き換え）の両方がここを通る | Rust のオブジェクトではないメモリへの生ポインタの書き込み | — | — |
| J3 | `mem::call`（`pub unsafe fn` と中の `transmute` + 呼び出し）。`CodeMem::enter`（`pub unsafe fn`、範囲を見てから `call` を呼ぶ） | 領域の先頭の trampoline を `extern "sysv64" fn(usize, usize, usize, usize) -> u64` として呼ぶ。trampoline は `rbx` `r12` `r13` を保存して 3 つの固定レジスタに置き、本体を `call` する | Rust がコンパイルしていないコードの呼び出し。生成コードが何をするかは Rust の検査の外（docs/jit.md 4.6 の 1〜5） | — | — |

docs/jit.md 4.6 の表との違い: J3 は `garuby::jit::enter` に置く予定だったが、jissan のテストが生成コードを走らせるのに要るので `jissan::mem` に置いた。`call` も `enter` も `unsafe fn` のままにした: TOSSAN は任意のアドレスへの `store` を書けるので、safe な口にすると safe なコードだけでメモリを壊せる。段 2 で `call` を足した理由: `enter(&self, ..)` は走っている間 `CodeMem` を借りたままになるが、garuby では生成コードの helper（`jit_op`）が次の関数をコンパイルして同じ `CodeMem` に `install` する。`call` は trampoline のアドレスだけを受け取り、`CodeMem` を借りない。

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

### 3.3 garuby の側: 機械語の呼び出しと、機械語が呼ぶ入口（`crates/garuby/src/jit/enter.rs`、段 2）

`jit/mod.rs` の `#[allow(unsafe_code)] pub(crate) mod enter;` の下の 1 ファイルだけ。helper の本体（`Vm::jit_op`・`jit_exit`・`jit_stress`・`enter_jit`）は `jit/rt.rs`（`vm` の子モジュール、safe）。第 1 回の `fix_div` / `fix_mod`（helper）は第 2 回で消した（jissan の `idiv`）。

| # | 場所 | 操作 | なぜ safe Rust で書けないか | safe な代わりの案 | 代償 |
|---|---|---|---|---|---|
| J3（garuby 側） | `enter::call`（safe な `pub(crate) fn`、中に `unsafe { jissan::mem::call(..) }`） | `Jit::entries` にある本体を、その frame の `&regs[base]` と `&frames[top]` で走らせる。`&mut Vm` を生ポインタにして `r12` に渡す | J3 と同じ（Rust がコンパイルしていないコード） | — | — |
| J4a | `enter::jit_op`（`extern "sysv64" fn(*mut Vm, u64) -> u64`） | `&mut *vm` して `Vm::jit_op`（インタプリタの op を 1 つ） | 生ポインタの参照外し。本体に入った Rust のフレーム（`enter::call` を呼んだ `enter_jit`）は `&mut Vm` を持ったまま止まっている | helper が `Vm` を thread-local から取る（jissan のテストの形） | A: helper の呼び出しごとに TLS の読みと `RefCell` の検査。`Vm` を thread-local に置くと、`run` の `&mut self` と両立しない（`Vm` 全体を `RefCell` の中に入れることになる） |
| J4b | `enter::jit_exit` | 同上で `Vm::jit_exit`（side exit: frame の pc を置く） | 同上 | 同上 | 同上 |
| J4c | `enter::jit_stress` | 同上で `Vm::jit_stress`（exit stress の数え） | 同上 | 同上 | 同上 |
| J4a' | `enter::jit_op_top`（jit3-calls） | 同上で `Vm::jit_op_top`（native call に関わらない本体の `jit_op`。frame は frame stack の一番上） | 同上 | 同上 | 同上 |
| J4g | `enter::jit_run`（jit3-calls） | 同上で `Vm::jit_run`（thunk: 機械語が積んだ frame をインタプリタが走らせる） | 同上 | 同上 | 同上 |
| J4h | `enter::jit_class`（jit3-calls） | 同上で `Vm::class_of`（native call の receiver の class の guard） | 同上 | class を機械語が heap から直接読む（段 4、heap の配置が決まってから） | A: 段 4 で消える見込み（load 1 + 比較） |
| J4i | `enter::jit_count`（jit3-builtin） | 同上で `Vm::jit_count`（`GARUBY_JIT_STATS` のときだけ機械語に入る: `Interp` の site ごとの回数） | 同上 | 同上 | 同上 |
| J4j | macro `enter::op_entries!` の中の `&mut *vm`（jit3-builtin。キーワードは 1 つ、展開で入口 18 個: `jit_getlocal`・`jit_setlocal`・`jit_aref`・`jit_size`・`jit_ltlt`・`jit_getivar_at`・`jit_setivar_at`・`jit_attr_get`・`jit_attr_set` と `jit_do_send`・`jit_do_ltlt`・`jit_do_plain`・`jit_do_aset`・`jit_do_size`・`jit_do_const`・`jit_do_yield`・`jit_do_other`・`jit_do_binary`） | 同上で、op ごとの helper（`Vm::jit_*`: `run` のループがその場で処理する op と `attr_*` の send を、値を引数で受けて行う。docs/jit.md 5.9）と、op を行う関数を直接呼ぶ `Vm::jit_direct` | 同上。入口はどれも `(vm, u64...) -> u64` で、引数は macro が `Value::from_raw` / 整数に直すだけ（ポインタとして使う引数は無い。`jit_do_*` の `frame` は J4e の `record_pc` に渡る） | 同上。入口を 1 つにして op の種類を引数で渡す（J4a の `jit_op` の形） | M: 入口の中の分岐が戻る（Optcarrot `--jit` 62.4G → 32.2G のうち、helper を分けた分。5.9） |
| J4e | `enter::record_pc` の `(*frame).jit_pc(pc)`（jit3-calls。束 3 で `enter::jit_op` の入口から、`run` のループの op でなかったときだけ通る `Vm::jit_op` の遅い経路に移った） | `r13`（走っている frame の記録）の `flags` を読み、`COMPACT` でなければ pc を書く（`func` と `base` は読まなくなった: 機械語が関数を即値で、`rbx` を引数で渡す） | 生ポインタの参照外し。機械語が native call で積んだ frame の記録は `frames`（`Vec<Frame>`）の長さの外（容量の中）にありうるので、`frames[i]` では届かない | (1) 機械語が call のたびに `Vec` の長さを書く、(2) helper が毎回 `jit_sync`（長さを合わせる）してから `frames.last_mut()` | (1) A: native call 1 回に store 2（push と pop）。`Vec` の長さの offset を機械語が知る（J5 の probe が要る）。(2) M: `jit_op` 1 回に約 10 命令（nbody `--jit` で +2.2 %、jit3-calls が測った） |
| J4f | `enter::set_frames` の `frames.set_len(depth)`（jit3-calls） | 機械語が積んだ frame の記録までを `frames` の長さに入れる（`Vm::jit_sync`: `slow_op`・side exit・thunk の前） | `Vec::set_len`。長さの外の要素を初期化済みと言い張る | J4e の (1) | 同上 |
| J4d | `enter::jit_exit` の `slice::from_raw_parts(saved, words)` | side exit の共通コード（jissan の emitter の tail）が native stack に置いた `SAVED_WORDS` 語（jito3-float から 24: 割り付けできる整数レジスタ 7 + 詰め物 1 + xmm0〜15 の 16。それまでは 8）と、その上の本体の native frame を `&[u64]` として読む。`Vm::jit_exit` が exit の記録（`Jit::exit_moves`）に従って、値を frame のレジスタへ書く（docs/jit.md 5.4） | 生成コードのスタックの生ポインタ。長さは `SAVED_WORDS` + その stub の記録にある native frame の語数（`ExitInfo::stack`、jissan の `Code::stack_slots`） | 第 1 回の形: stub ごとに store の機械語を出す（データにしない） | A: exit 1 つごとに store の機械語（Optcarrot のように guard の多い関数でコードが増える。docs/jit-survey.md C4）。値の居場所を表にできないので、段 5 の inline frame・unbox した値の復元を stub のコードで書くことになる |

守らせていること / いないこと:

1. **`enter::call` が safe な口である根拠**: 本体のアドレスは `Jit::entries`（`compile` が jissan から受け取ったものだけを入れる。`pub(crate)`）から来る。debug build は `Jit::owns`（領域の中か）を assert する。release では見ない（呼び出しごとの検査を省いた: 入口 1 回で約 8 命令）。`crate` の中の safe なコードが `entries` に勝手なアドレスを入れれば壊れる（`Vm::codes` に勝手な `Code` を入れられるのと同じ信頼の範囲）。
2. **J4 の aliasing**（fiber_os の決まり 1 と同じ形）: 本体が走っている間、`enter_jit` のフレームは `&mut Vm` を持ったまま何も読まない・書かない。helper の `&mut *vm` が唯一の使用中の参照で、helper が戻ると消える。`enter_jit` は `enter::call` の前に `Vm` から読んだ参照を、戻った後に使わない（`base` と `n` は整数。frame は戻ってから取り直す）。
3. **helper の中の panic は `extern "sysv64"` の境目で abort になる**（unwind は生成コードのフレームを通れない）。`jit_op` の中の `unreachable!` や境界検査が落ちると、Rust の panic メッセージの後で abort する。
4. **生成コードそのもの**（docs/jit.md 4.6 の 1〜5）は Rust の検査の外。段 2 の生成コードが触るメモリは、frame のレジスタ（`slot_limit = Code::nregs` 未満、jissan の検証器が見る）と `Vm::redefined` の 1 バイトの読み（offset は `offset_of!`）だけ。heap は読まない。
5. **helper を呼ぶ前と、`Try` の native call の前に、helper / handler が読むレジスタは slot に居る**（`jit/lower.rs` の `check`、コンパイルのたび）。**home を持たない値は heap 参照でありえない**（同、KASSAN の検証器の「register を持つ」と合わせて）。
6. **J4e / J4f が頼っていること**（jit3-calls）: (a) `r13` は走っている context の `frames` の中の記録を指す（`enter_jit*` が `&frames[n - 1]` を渡し、native call は 48 バイトずつ進めて戻す。進めてよい上限は `Ctx::jit_limit` で、`enter_jit_calls` が `MAX_FRAMES - 1` 以下・`frames` の容量の中に置く）。(b) 長さの外の記録は、機械語（`lower::frame_record`）が `cref` と `flags` の 1 語（記述子の番号と `COMPACT`）だけを書いたもの（jit3-calls 束 3、docs/jit.md 5.7。束 2 では全 field を書いていた）。callee の frame が記録を要ると分かった call site は束 2 と同じく全 field を書く（`Callee::full`）。`set_frames` の直後に `Vm::jit_sync`（`jit_op` では `enter::record_pc` の結果）が一番上の記録の `flags == COMPACT` を見て、`COMPACT` の続く限り下まで `jit_fill` で全 field を書き直してから、ほかのコードに `frames` を見せる（`jit_fill` が読むのは `flags` と `cref` だけ）。全 field の記録の下に `COMPACT` が残らないことは、全 field を書く call site が自分の frame の記録の `flags` を先に検査することで保つ。`Frame` は整数だけの struct で、どのビット列も妥当な値（一度も書かれていない語を整数として持つ `&mut Frame` を作る点は、読む前に必ず書くことに頼っている）。(c) `set_frames` は容量を assert する（release でも）。(d) `frames` は固定容量で動かない（docs/frames.md）。Fiber の切り替えは helper の中でだけ起き、context ごとに `frames` と `jit_limit` を持つ。

7. **生成コードが heap を読み書きする**（jit4-heapread 2026-12-23、docs/jit.md 5.14、`jit/lower/heap.rs`。Rust の `unsafe` は増えていない: `grep -rn unsafe crates/*/src | wc -l` は 102 のまま）。4 の「heap は読まない」はここまで。生成コードは object のアドレス（値そのもの）から header の class / shape / kind / shape の frozen bit、plain object の slot、Array の `ptr` / `len` と要素、要素の block の header、環境の `parent` と変数を読み、slot・要素・変数・Array の `len` を書く。頼っていること: (a) 読む前に「参照である」（下位 3 bit が 0 で 0 でない）を検査する。`self` だけは、body が `self` の class を仮定し（入口で毎回確かめる `self_class`）、その class の値が即値でありえないとき（`Vm::jit_sites` の `self_heap`）に省く。(b) slot の読み書きは shape の語の比較の後（`Heap::slot` の呼び手の決まりと同じ: その shape は slot が in line で、その番号まである）。要素は class の語が `ARRAY` で、添字が Fixnum で `len` 未満のとき。push は block に空きがあるとき。環境は検査なし（コンパイラが配置を決めた。`Heap::env_var` と同じ）。(c) **参照は現在のもの**: object の値は home を持つ KASSAN の値で、呼び出しの後は jissan の割り付けが slot から読み直す。object から取ったアドレス（`ptr`、外側の環境）は TOSSAN の `derived` の値で、呼び出しをまたいで生きていると jissan の検証器が拒む。in line の道に呼び出しは無い。(d) 機械語に object のアドレスは無い（class と shape は番号）。singleton class の番号の使い回しは `Jit::deps` で body ごと無効にする。checking build（`gc_check`）でも生成コードは検査を足さない: stale な参照は fresh ranges なら fault する。safe な代わりの案: helper を呼ぶ（今までの形。Optcarrot `--jit` で 25.48G → 14.07G の差がその代償）。
8. **生成コードが heap に object を作る**（jit4-alloc 2026-12-23、docs/jit.md 5.15、`jit/lower/alloc.rs`。Rust の `unsafe` は増えていない: `grep -rn unsafe crates/*/src | wc -l` は 102 のまま）。生成コードは `Vm` の固定 offset（`offset_of!(Vm, heap) + HEAP_TOP` / `HEAP_LIMIT`、`Vm::jit_heap`）から `top` と `limit` を読み、`top + bytes <= limit` のときだけ `top` を進めて、その範囲に header と全部の語を書く（`Class#new` の plain object、要素 8 個以下の Array literal、24 バイト以下の String literal）。instance variable を足す set は、shape の語の比較と「header の `words` が slot を含む」の比較の後に slot と shape の語を書く。頼っていること: (a) **`top + bytes <= limit` が「collection が要らない」の全部**（docs/heap2.md 6.4.5。`limit <= soft_limit <= space.end()` なので、比較が通れば書く範囲は mapping の中）。GC stress では `limit` が space の base で、比較は必ず落ちる。(b) **bump から最後の語の store まで呼び出しが無い**（GC point が無い）: 半分しか書いていない object を collection は見ない。比較が落ちたら何もせずにインタプリタの op へ行く（そこで collection する）。semispace は消さずに使い回すので、slot は全部 nil を書く。(c) 書く語は heap の constructor と同じ: `Heap::plain_header` / `Heap::literal_words`（`const fn`、heap/object.rs）が `Heap::header` / `new_array` / `new_string` と同じ式を使い、`heap/tests.rs` の `words_in_line` が constructor の作った object の語と比べる。大きさは `Heap::object_bytes` / `array_bytes`。`LARGE_BYTES` に届く大きさは in line にしない（`literal_words` が `None`）。(d) 作った object のアドレスは TOSSAN の `derived` の値で、`initialize` の native call の前に callee の `self` の slot（と send の値の register）に書き、戻ってから slot から読み直す。(e) in line の道は割り当てを数えない（`allocs_since_gc` は遅い道のもの）。`GARUBY_GC_STRESS=N` が正確なのは stress が in line の道を止めるから。(f) slot の数（`Class::slots_hint`）が育ったら、その class の object を作る body を無効にする（`Jit::alloc_deps`、`Vm::jit_slots_grew`）。小さい object のままでも正しい（足す set は `words` を検査して遅い道へ行く）が、変数が外に出る。safe な代わりの案: helper（`Vm::class_new`）を呼ぶ（今までの形。binary_trees `--jit` で 5.12G → 0.80G の差がその代償）。
確かめたこと: `cargo test --release`（`ruby_programs_with_jit*` の 4 モードで tests/rb の 360 本を JIT threshold 1 で走らせる。GC stress・exit stress 3 と 1・no-opt）、`make test JIT=1`（数は docs/jit.md 5.2）。Miri では流していない（機械語は Miri の外）。

## 4. 生メモリの上のヒープ（`heap/`。H1a〜H1b の commit D までは `heap2/`、heap4-e が改名）

設計は docs/heap2.md（参照 = object のアドレス、16 バイトの header と slot を生メモリに並べる、Cheney）。5.6 の見積もりは約 60、実際は 21（H1a の 19 と、heap4-a の #20・#21）: 生の読み書きを 5 つの小さな関数（#12〜#16）に集め、collector（`gc.rs`）・accessor・Array / String の view（`buf.rs`）はそれだけを使う。heap4-c（H1b の commit C、2026-12-22）からインタプリタと JIT の helper がこれを使う（それまでは単体テストだけ）。module の名前は heap4-e（commit E、2026-12-23）で `heap2` から `heap` にした。下の記録の `heap2` はそのときの名前。

番号はコードのコメント（`// unsafe N:`）と同じ。

| # | 場所 | 操作 | なぜ safe Rust で書けないか | safe な代わりの案 | 代償 |
|---:|---|---|---|---|---|
| 1 | `mem.rs` `unsafe extern "C" { mmap, munmap, mprotect, madvise, sigaction, write }` | libc の宣言 | 外部関数の宣言は 2024 edition で `unsafe extern` | `libc` / `rustix` crate | A: `unsafe` が crate の中に移るだけ。依存が 1 つ増える（fiber_os #1 と同じ） |
| 2 | `mem.rs` `raw_alloc` の `alloc_zeroed` | large payload（4 KiB 以上の要素・バイト列）と、Miri 用の space（`Backing::Alloc`）を Rust の allocator から取る | 生のメモリ | large payload を `Vec<Value>` / `Vec<u8>` で持つ | A: JIT が `ptr` から固定 offset で読めなくなる（`Vec` の field の順は決まっていない、docs/jit.md 4.6 J5）。小さい payload と別の読み方になり、`a[i]` に分岐が 1 つ増える |
| 3 | `mem.rs` `raw_free` の `dealloc` | 上の解放（collection の後の sweep、`Drop`）。`raw_alloc` が返したポインタ（large list と `Space` が持つ）で返す | 同上 | 同上 | 同上 |
| 4 | `mem.rs` `info` の `p.as_ref()` | SIGSEGV handler と `Drop for Space` が、この thread の検査モードの space の一覧（`Box<Info>` の生ポインタの list）を読む | signal handler は借用を受け取れない。thread-local の list に生ポインタで置く | handler を入れない | A: stale な参照は素の SIGSEGV になり、fiber のガードページ・ほかの fault と区別が付かない（メッセージが出ない）。検査そのもの（fault）は残る |
| 5 | `mem.rs` `Space::new` の `mmap` | space の予約（`MAP_NORESERVE`: semispace 2 つで 128 GiB、検査モードは 1 TiB のアドレス空間。触ったページだけ実体になる） | FFI。生のメモリ | `Vec<u64>` を space にする | A: 検査モードの「毎回新しい範囲・抜けた範囲を `PROT_NONE`」ができない（stale な参照の検査を失う）。伸ばすと再割り当てでヒープ全体が JIT コードの下で動く。実体は docs/heap2.md 5.6 の表 |
| 6 | `mem.rs` `Space::flip` の `mprotect(PROT_NONE)` と `madvise(MADV_DONTNEED)` | 検査モード: collection が抜けた範囲を読めなくし、ページを返す | FFI。生きた object が残る範囲に行うと、正しい参照が fault する | 行わない（release build の構成 `Semispaces`） | M: 検査を失う。行う代償は collection 1 回に syscall 2 つ（`workloads_under_stress` は 3 構成それぞれ 3,763 回の collection をして debug build で計 0.17 s。全体のテストでの時間は docs/heap2.md 6.10、docs/todo.md） |
| 7 | `mem.rs` `Drop for Space` の `munmap` | space を返す | FFI | 返さない | A: `Heap` を作るたびにアドレス空間が残る（テストは数十個作る） |
| 8 | `mem.rs` `on_fault` の `(*si).addr` | handler が fault したアドレスを読む | kernel が渡す生ポインタ | 4 と同じ | 4 と同じ |
| 9 | `mem.rs` `on_fault` の `write(2, ..)` | handler が「a stale reference 0x… of collection N (now M)」を出す | FFI（`eprintln!` は lock と割り当てをするので handler の中で使えない） | 4 と同じ | 4 と同じ |
| 10 | `mem.rs` `on_fault` の `sigaction`（戻す） | ヒープの外の fault: 前の handler（std の stack overflow 検査、その先は既定）に戻して return する（同じ fault がもう一度起きて、そちらが処理する） | FFI | 4 と同じ | 4 と同じ |
| 11 | `mem.rs` `install_fault_handler` の `sigaction` | handler を入れる（プロセスに 1 度。main.rs の起動で `init_checks` が呼ぶ。fresh ranges のときだけ） | FFI。プロセス全体の状態を変える | 4 と同じ | 4 と同じ |
| 12 | `object.rs` `rd::<T>(addr)` | header の field・slot・block の語を読む | `Value` はコンパイラの知らないアドレス | docs/heap2.md 2 章の (a) / (b): `Vec<Object>` への index | M: ivar の読み 1 回に 4 命令と load 2 つ（docs/heap2.md 3 章）、割り当て 1 回 660〜740 命令（同 1 章。この heap は churn で 39.0） |
| 13 | `object.rs` `wr::<T>(addr, v)` | 同じものを書く | 同上 | 同上 | 同上 |
| 14 | `object.rs` `slice(addr, n)` | slot・要素・バイト列・in-line の語を `&[T]` にする（`Heap::slots` / `array` / `string` / `env_vars` / `inline_*`） | 同上。長さは header か block が持つ値 | 同上 | 同上 |
| 15 | `object.rs` `slice_mut(addr, n)` | 同じものの `&mut [T]`（呼び出し元は `&mut Heap` を持つ） | 同上 | 同上 | 同上 |
| 16 | `object.rs` `copy_words(from, to, n)` | object と block を to-space へ、伸ばした payload を新しい block へ写す | 同上 | 同上 | 同上 |
| 17 | `object.rs` `payload::<T>(p)` | `EXTERNAL` な object が持つ Rust の値（`Box<RHash>` など）の `&T`。object の語は `Box` のポインタ（`*mut u8` で読み書きし、`copy_words` が provenance ごと写す） | 所有権が生メモリを通る | payload を `Vec` に置いて object からは index | A: Hash の操作 1 回に load が 1 つ増える（docs/heap2.md 5.6） |
| 18 | `object.rs` `payload_mut::<T>(p)` | 同じものの `&mut T`（`Heap::external_mut` と collector の trace） | 同上 | 同上 | 同上 |
| 19 | `object.rs` `drop_payload::<T>(p)` の `Box::from_raw` | 写されなかった object の payload を drop する（collection の後、`Drop for Heap`） | 同上 | 同上 | 同上 |
| 20 | `object.rs` `inline_ref::<T>(addr)` | Proc・Binding・Method の field（header の直後に置いた `repr(C)` の `ProcData` / `BindingData` / `MethodData`）を `&T` にする（`Heap::proc` / `method` / `binding`、`Collector::class_refs`）。heap4-a | アドレスを struct の参照にする cast。その kind の object に `T` が書いてあることはコンパイラには見えない | (a) 語を 1 つずつ `rd` して struct を組み立てて値で返す。(b) `EXTERNAL` にして `Box<ProcData>` を持つ | (a) M: `proc` / `binding` を読むたびに 72 バイト前後の copy（block の呼び出しごとに `Vm::proc_data` が読む）と、field を書き戻す関数が field ごとに要る。(b) A: Proc 1 つに割り当てが 1 つ増え、collection のたびに `externals` の list に載る |
| 21 | `object.rs` `inline_mut::<T>(addr)` | 同じものの `&mut T`（`Heap::proc_mut` / `binding_mut`。呼び出し元は `&mut Heap` を持つ） | 同上 | 同上 | 同上 |

### 4.1 safe な口が守らせていること / 守らせていないこと

`Heap` と `Collector` の `pub` な関数はどれも safe。`heap` の中で検査していること:

- **参照を作るのは `heap2` だけ**（heap4-a から可視性ではなく grep の決まり、docs/heap2.md 6.4.3）: `Value` は `crate::value::Value` 1 つになり、`from_addr` / `addr` / `from_len` / `as_len` は value.rs の `pub(crate)`（value.rs は `heap2/` の外なので `pub(in ..)` にできない）。検査は `grep -rn 'from_addr' crates/garuby/src` が value.rs の定義と `heap2/` だけに当たること（heap4-a で確かめた）。機械語の語を `Value` にする `from_raw` は `jit/` だけ。
- **in-line の struct の型**（#20・#21）: `Inline` は sealed で、kind ごとに型は 1 つ（`ProcData` = `Kind::Proc`、`BindingData` = `Kind::Binding`、`MethodData` = `Kind::Method`、data.rs）。その kind の object を作るのは `new_inline_of::<T>` だけで、型なしの `new_inline` は private（Float・Range・Fiber 用）。`Value` の field が先頭の語に並び、数が `Kind::inline_values` と同じことは data.rs の `const` の assert が見る（collector はその語だけを辿り、残りは `copy_words` で写す）。struct の padding を整数として読む経路は無い（`inline_raw` は消した）。
- **種類**: accessor は `is_ref`（下位 3 bit が 0 で、0 でない）と header の `kind` を見てから中身を読む（`array` / `string` / `float` / `range` / `external` は違えば `None`、`slots` / `env_*` / `inline_*` / `array_push` などは panic）。
- **`EXTERNAL` の型**: kind ごとに payload の型は heap に 1 つ（`new_external` が `TypeId` を覚え、別の型は panic。`external::<T>` は `TypeId` を比べてから参照にする）。
- **Array / String の view**（`buf.rs`、`unsafe` 無し）: `Buf<'h, T>` は `&'h mut Heap` と object のアドレスを持ち、`T` は sealed（`Value` = Array、`u8` = String）。`with_array` / `with_string` が kind を確かめてから作る。長さを変える操作は「容量を確かめる（`grow`）→ 書く → `len` を書く」の順で、slice は `len` までしか作らない（伸ばす先の書き込みは #13 の `wr` と #15 の `slice_mut` を、容量を確かめた範囲に）。view が生きている間は heap を借りているので、割り当ても collection も起きない。
- **block と object の区別**: block の header の mark（全 bit 1）は object の shape の位置にあり、shape が全 bit 1 になることは無い（`SHAPE_EXT` は Plain だけ、`SHAPE_SIDE` は Plain 以外だけ。`header` と `new_object` が assert、`set_shape` / `copy_slots` は object の持つ 2 bit を残す）。
- **長さ**: slice の長さは header の `words`・Array / String の `len`・block の容量から取る。`grow_slots` は `MAX_SLOTS`（65,533）、`new_env` は `MAX_ENV_VARS` を assert する（`words` は 16 bit）。
- **space の終わり**: limit を越える割り当て（collection の直後・payload の伸び）は `bump_slow` が space の終わりを assert する（越えたら「the heap is full」で panic）。

検査していない（`Vm` の側の決まりとして守る）こと:

1. **参照は current であること**（fiber_os の決まり 1 と同じ形。docs/gc.md の「割り当て・呼び出しをまたいでヒープ値を Rust の変数に持たない」）: accessor に渡す `Value` は、最後の GC point（collection）の後に root から読んだか、作ったもの。`Value` は `Copy` なので、古い参照を持ち続けることを借用検査は止めない。release build では、古い参照を辿ると別の object かその途中を読む（今の heap.rs では「違う object」で済んでいたものがメモリ安全性の穴になる）。**検査モード**（debug build と feature `gc_check` の既定、`Backing::FreshRanges`）では、抜けた範囲が `PROT_NONE` なので辿った所で fault し、handler がメッセージを出して abort する。fault しない構成（`Semispaces` / `Alloc`）の debug build では accessor が範囲を assert する（「a stale reference」）。collector は root と object の中の参照が from-space にあることを assert する（「a stale root」）。どれも捕まえないもの: 比べる・しまうだけで辿らない古い値。
2. **`start` から `finish` の間に割り当てない・accessor を呼ばない**（`Collector` が受け取った値は `Collector::class` / `each_copied` で読む）。検査していない。
3. **slice は GC point をまたがない**: `&[Value]` は `&Heap` を借り、割り当ては `&mut Heap` を取るので借用検査が保証する。
4. **generated code（JIT）が書いている間、Rust の参照がヒープの中に生きていない**（fiber_os #9 と同じ立場: どの参照も `Vm` を借りているので、生成コードへの呼び出しをまたがない）。H1a では生成コードはまだ無い。
5. **`Heap` は thread をまたがない**: `Space` が `!Send`（検査モードの一覧は thread-local）。`Vm` を作るのは main.rs:124 の 1 か所で、main.rs:143 が起こす thread の中（行は heap4-e 76af77d）（読んで確かめた、docs/heap2.md 6.5.5）。
6. **`&Heap` 越しの書き込みは header の identity の語と、String の coderange の 2 bit（`Heap::coderange`、enc-1 2026-12-24。`kind`・`flags`・`words` の 32 bit の語を読んで書き戻す。同じ理由で slice と重ならない）だけ**（heap3-design、`Heap::identity(&self)` が #13 の `wr` で書く。counter は `Cell`）: accessor が渡す slice（slot・変数・in-line の語は +16 から、要素とバイト列は block の中身）は header を含まないので、生きている `&[Value]` / `&[u8]` と重ならない（docs/heap2.md 6.4.4）。heap4-a の Miri（4.2）に含めた。
7. **検査なしの accessor（#22、heap4-c の commit D、docs/heap2.md 4.5）は、呼び出し元が先に比べたものを信じる**: `Heap::slot` / `set_slot`（plain object の in-line の slot）、`env_outer` / `env_var` / `set_env_var`（環境）、`elems` / `elems_mut`（Array の要素）は、release build では kind も添字も見ずに #12〜#15 で読み書きする。呼び出し元が守ること: `slot(v, i)` は `v` の shape の語を「slot `i` を持ち、`SHAPE_EXT` も `SHAPE_SIDE` も立っていない shape」と比べて一致した後（inline cache の hit。cache の `SLOW_SLOT` が立っている index はこの経路に入れない）、`env_*` はコンパイラの出した深さと index（`GetLocal` / `SetLocal` の operand）で、`elems` は `class(v) == ClassId::ARRAY` を見た後（その class を持つのは Array だけ。singleton class を付けた Array は class が変わるので遅い経路に行く）。違えば別の object かその外を読み書きする。debug build と `gc_check` は kind・shape の bit・添字を assert する（`check_slot` / `check_env`）。場所: vm.rs の `run_body` の ivar・`GetLocal`・`SetLocal`・`OptAref`・`OptSize`、`ivar_hit` / `ivar_store`、`opt_aset` / `opt_ltlt`、jit/rt.rs の `jit_getlocal`・`jit_setlocal`・`jit_getlocal0`・`jit_setlocal0`・`jit_aref`・`jit_ltlt`。**safe な代わりの案と代償**: 検査つきの `Heap::slots(v)[i]` / `env_var` の検査つき版 / `Heap::array(v)` を使う（commit C の形）。計測（命令数、jit なし）: 検査つきの accessor だけの build（commit C の途中、`request_tidy` を入れる前、1 回ずつ）で fib 10.27G・optcarrot 48.99G・nbody 17.32G、D の後（3 回の最小）は 9.92G・45.34G・14.24G。差には `request_tidy` と `send_op` の分岐の形の変更も含み、accessor だけの差は切り分けていない（値は docs/heap2.md 6.10）。

### 4.2 確かめたこと

- `cargo test -p garuby --lib heap2::`（debug と `--release`、15 本 + 子プロセス用 2 本 + 計測用 2 本）: 3 つの構成（`Semispaces`・`FreshRanges`・`Alloc`）それぞれで、移動と到達、slot の外出し（`EXT`）と copy で inline に戻ること、payload の伸び・縮み・`dup`・large、環境と in-line の種類、`EXTERNAL` の trace と drop、閾値、STRESS（毎割り当てで collection）の下の同じテストと 2 つの workload。
- 検査モード: 子プロセスで古い参照を辿ると SIGABRT と「a stale reference 0x… of collection 1 (now 2)」（`stale_reference_faults`）。handler を入れたまま機械スタックを溢れさせると、std の「has overflowed its stack」がそのまま出る（`other_faults_stay`）。fiber のガードページ（fiber_os #3）への fault は試していない: handler は `SA_ONSTACK` で、ヒープの範囲でなければ前の handler に戻すので、入れる前と同じ経路（std の handler → 既定の SIGSEGV）になる見込み。
- **Miri**（heap3-checks 2026-12-22、nightly 2026-12-21、d72c6c5 の写し）: `cargo +nightly miri test -p garuby --lib heap2::` で 18 本 ok・4 本 ignored（子プロセス用 2、計測用 2）、**UB の報告 0**、729 s（上限 50 分）。Miri では space はどれも `Alloc`（`std::alloc`、`mmap` と handler は使わない）なので、テストは `Alloc` だけで回し、4 本は大きさを絞る（docs/heap2.md 6.3）。子プロセスを起こす 2 本は Miri では何もしない。

- **heap4-a（2026-12-22、H1b の commit A）**: `cargo test -p garuby --lib heap2::` は debug・release とも 27 本 ok・4 本 ignored。足したテスト: side table（entry だけから届く entry、自分を指す entry、死んだ object の entry、`dup`、`remove_slot`）、Plain の `push_slot` / `remove_slot` / `copy_slots`、Proc・Method・Binding・Fiber（関数ポインタを含む `Method` が collection をまたいで同じ）、`RHash`・`BigInt`・`ExceptionData` の payload と `Collector::class_refs`、`Buf<Value>` / `Buf<u8>` の全メソッドを `Vec` の同じ呼び出しと 4,000 手突き合わせる（large block の境をまたいで伸び縮み、間に collection）、`with_array` の中の伸長で collection が起きないこと、毒（`GARUBY_GC_POISON=1`）。Miri（nightly 2026-12-21、de94146 の写し、`cargo +nightly miri test -p garuby --lib heap2::`、上限 4 GiB・55 分）: **27 本 ok・4 本 ignored・UB の報告 0**、1,429 s（load average 20〜45 の間。heap3-checks の 18 本は 729 s）。`identity(&self)`（下の決まり 6）も含む。Miri では `buf_methods_*` は Array 600 手・String 150 手、`buf_growth_and_collections` は 280 周で collection は 16 割り当てごと。1 つ前の実行（f675044）は `method_binding_fiber` の assert が 1 つ落ちた: テストが「しまった関数ポインタ」と「もう一度取った関数ポインタ」を比べていて、Miri は関数をポインタにするたびに別のアドレスを与える（heap の不具合ではない。しまったポインタと比べるように直した）。log は `~/ruby/src/trials/2026-12-22-garuby-jit-teams/gates/heap-4/heap4-a-miri.txt`。

- **heap4-e（2026-12-23、H1b の commit E: `heap2` → `heap` の改名）**: `cargo test --release -p garuby --lib heap::` は 28 本 ok・5 本 ignored（`config_from_the_environment` に `GARUBY_GC_STRESS_CALLS` の 3 つの場合を足した）。Miri（nightly 2026-12-21、a4c0fe3 の写し）: `cargo +nightly miri test -p garuby --lib heap::` で 28 本 ok・5 本 ignored、**UB の報告 0**、1,033 s。警告は前と同じ種類だけ（integer-to-pointer cast の 8 か所: 4.3、fdlibm.rs の `f64::INFINITY` の deprecated: docs/todo.md）。出力は `~/ruby/src/trials/2026-12-22-garuby-jit-teams/gates/heap-4/heap4-e-miri-a4c0fe3.txt`

### 4.3 provenance（整数からポインタへ）

heap3-checks で、整数をポインタに戻す所を 10 → 6 にした（Miri の integer-to-pointer cast の警告の場所の数も 10 → 6）。`EXTERNAL` の payload は object の語に `Box` のポインタとして置き（`*mut u8` で読み書き。`copy_words` は `copy_nonoverlapping` なので provenance ごと写る）、large block と `Backing::Alloc` の space は `raw_alloc` が返したポインタを large list と `Space` が持って `raw_free` に返す。`mmap` の space も `Space::ptr` から `with_addr` で `mprotect` / `madvise` / `munmap` に渡す。

残る 6 つ（#12〜#16 の `rd`・`wr`・`slice`・`slice_mut`・`copy_words` の 2）は `with_exposed_provenance` のまま。heap4-a で #20・#21（`inline_ref`・`inline_mut`）が同じ形で加わり、Miri の警告の場所は 8 つ。理由: 参照（`Value`）は object のアドレスそのもので、ヒープの語にも JIT の生成コードにも整数として入る（docs/heap2.md 4.1）。strict provenance にするには、アクセスのたびにアドレスを「その memory を指すポインタ」の `with_addr` にする必要があり、(1) `Heap` の space の base（と large block ごとのポインタ）を accessor・collector の全経路に渡すと、release build で accessor 1 回に base の load が 1 つ増える（今の `obj` は release では load しない）、(2) `top` / `limit` をポインタにして bump の経路だけ strict にしても、`Value` から読む側は (1) と同じ。large block は space の外の別の割り当てなので、1 つの base からは作れない（ヒープの語 `Indexed::ptr` にポインタとして置けば読めるが、そこを読む `rd` が先に exposed）。どれも性能の経路（`rd` / `wr`）の命令数を増やすので入れていない。`-Zmiri-strict-provenance` では最初の `wr`（object.rs:216、`Heap::header`）で止まる（unsupported operation）。exposed provenance は Rust の決めた意味のある操作で、UB ではない: Miri はどの exposed な割り当てでもない所への読み書きは捕まえ、どの割り当てかの取り違え（隣の割り当てに入る添字の誤り）は捕まえない。

io-2（docs/io.md）の前 115（int-1 の後）→ 後は下の 6 章。

## 5. signal（`crates/garuby/src/signal_os.rs`、int-1、2026-12-24）

設計は docs/interrupts.md。`unsafe` はこの 1 モジュールだけ（`lib.rs` の `allow`）。handler がすること（`interrupt.rs`）と `trap` など（`signals.rs`）は safe。

| # | 場所 | 操作 | なぜ要るか | safe な代わりの案 | その代償 |
|---|---|---|---|---|---|
| S1 | `extern "C"` | `sigaction`・`pthread_sigmask`・`kill`・`ppoll` の宣言 | std に signal の口が無い | `libc`・`signal-hook` crate | 依存が増え、`unsafe` は crate の中に移るだけ。構造体の配置（Linux の x86-64 と arm64）を自分で書かずに済む |
| S2 | `words` | `Vm::ints`（全部 atomic）への生ポインタの参照外し | handler は引数を受け取れない。機械語は上限と flag を `Vm` からの固定の距離で読む | `Vm` の外の static に置く | 機械語の読みごとに番地の load が 1 つ増える |
| S3 | `set`・`now` | `sigaction` の呼び出し | handler の登録 | 無し | — |
| S4 | `set_mask` | `pthread_sigmask` | signal をインタプリタの thread だけで受ける。handler が VM と同時に走らないことの根拠 | どの thread でも受けて、印だけ立てる | 印と上限の書き込みに、別の thread との順序（fence）が要る |
| S5 | `send` | `kill` | `Process.kill` | `kill` コマンドを起こす | 自分宛ての signal が、戻る前に届く保証が無くなる |
| S6 | `wait` | `ppoll`（`sleep` と、backquote の出力を待つ所） | 「見てから待つ」の間に来た signal を取りこぼさない | `thread::sleep` を短く刻む | 起きる回数が増え、届くのが刻みの分遅れる |
| S7 | `Shared` の `Sync` | `UnsafeCell` の static | インタプリタの loop が読む表 | `AtomicU8` / `AtomicU16` | **測った**: LLVM が atomic の読みを `test` のメモリ operand に畳まない。演算 1 つにつき +1 命令。atomic の版は全体で loop +2.6 %、gcd +2.0 %、fib +1.4 %、tak +1.1 %（呼び出しの検査と `check_ints` の置き方の分も入った値）、今の形は 4 本とも 0.001 % 以下。1 byte にするのは、2 byte の volatile も畳まれなかったため |
| S8・S9 | `Shared::get` / `set` | volatile の読みと書き | 同上 | 同上 | 同上 |
| S10〜S12 | `Timer` | `gettid`・`timer_create`・`timer_settime`（`syscall` で。libc の関数の名前は、起動のたびに 1 つ約 900 命令で引かれる。と S3 の `sigaction`） | 計算だけの Thread を止める時間切れ（docs/threads.md 4）。signal は interpreter の thread に届くので、`Shared` の前提（書くのは同じ thread）が保たれる | 2 本目の native thread が眠って印を立てる | `Shared` の表を別の thread から書くことになり、S7 で測った atomic の費用が全部の program にかかる。atomic の印 1 つだけにすると、loop の検査が増える |
| S13・S14 | `pass_on` | `rt_sigtimedwait`・`tgkill`（`syscall` で） | C 拡張の中に timer の signal を届けない（docs/threads.md 4）: timer の signal は専用の thread が受け、interpreter の thread が Ruby か Rust に居るときだけ送る | C の呼び出しごとの `pthread_sigmask`（unsafe は増えないが、system call が毎回 2 回以上） | `sigtimedwait` はその thread だけが待つ（作る前から全部 block してある） |
| S15 | `setsid` | `setsid`（`syscall` で） | `Process.setsid` | std には、子を作るときの形しか無い | 引数が無く、process の session を変えるだけ |

守らせていること: 添字は `assert!`、表への参照は作らない（値で読み書きする）、`connect` と `disconnect` は `Vm::run_main` の中だけ。
守らせていないこと: `Shared` をインタプリタ以外の thread から触らないこと（触るのは `vm.rs`・`interrupt.rs` だけ）。S2 の `Words` は `&mut Vm` の中にあり、handler の `&Words` と重なる。中身が全部 atomic で、handler は同じ thread の命令の間で走るので動くが、Rust の借用の決まりの上では機械語が `Vm` を書くのと同じ扱い（3.3 の J4 と同じ根拠）。

## 6. IO の system call（`crates/garuby/src/io_fd.rs`、io-2、2026-12-25）

どの関数も safe な口で、受け取るのは fd の番号・自分の buffer の slice・`&CStr` だけ。`blop.rs`・`io.rs`・`process.rs` は safe（`blop.rs` は `forbid`）。

**なぜ std で済まないか**: (1) `OpenOptions` は `RDONLY|CREAT` などの組を拒む。(2) `OwnedFd` は持ち主が 1 つの前提で、`IO.new(f.fileno)` は 1 つの fd に IO が 2 つある正しいプログラム（2 つ目の `close` は EBADF。検査つきの std は、そこで abort する）。(3) `dup2`・`flock` の signal・`umask`・`utimensat`・`waitpid(-1)` の口が無い。

**代わりの案**: `libc` / `rustix` crate。依存が 1 つ増え、`unsafe` は crate の中に移る（`rustix` の safe な口は `BorrowedFd` を取るので、番号から作る `unsafe` は残る）。

| # | 操作 | なぜ正しいか |
|---|---|---|
| IO1 | libc の宣言 | 型は Linux の x86-64・arm64 で同じ |
| IO2 | `lend`: 番号を `ManuallyDrop<File>` として 1 回だけ使う | 閉じない・持たない。開いていない番号は system call が EBADF を返す。read・write・pread・pwrite・fstat・ftruncate・fsync・fchmod・fchown・isatty はこれ 1 つを通る |
| IO3 | path を取る呼び出し（`open`・`mkfifo`・`utimensat`・`faccessat`） | `&CStr` は NUL で終わり、呼び出しの間生きている |
| IO4 | `close` | 番号。まだその番号を使う者がいれば EBADF か、次にその番号を取った file に当たる。それはプログラムの誤りで CRuby と同じ。garuby は std の `OwnedFd` の番号を外に出さない |
| IO5・IO6・IO10・IO11 | `lseek`・`shutdown`（IO5）、`dup3`・`flock`・`umask` | 数だけ |
| IO7 | `fcntl` | 引数が数の command だけ（`IO#fcntl` は許す番号の表を通る） |
| IO8 | `ioctl` | 渡された buffer の後に 256 byte の余白を置く（CRuby と同じ考え）。それより多く書く request は、CRuby でも同じく壊れる。**守らせていない決まり** |
| IO9 | `pipe2`・`waitpid` | 自分の変数への番地 |
| IO12 | `syscall(pidfd_open)` | 数だけ。番号 434 は全部の architecture で同じ |
| IO13 | `pthread_kill`（blop の worker を止める） | `JoinHandle` を借りている間は join されていないので、id は有効 |
| IO14 | `Command::pre_exec` | closure は fork の前に作った Vec を読み、system call だけをする（割り当て・lock なし） |

`signal_os.rs` に足したもの: S3 と同じ `sigaction`（`KICK` = 64 番の、何もしない handler。thr-1 までは SIGVTALRM。Thread の timer は system call を続けさせる `SA_RESTART` つき、`KICK` は終わらせるので付けない。handler の flag は signal の番号ごとなので、番号を分けた。`keeping` = 失敗した `exec` の後に SIGPIPE を元へ戻す 2 つ）、S6 の `ppoll` は 1 つの fd から slice になった。

## 7. C 拡張の互換層（`crates/garuby/src/cext/ffi.rs`）

設計は docs/cext.md。`unsafe` はこの 1 ファイルだけで、C から呼ばれる関数の本体（`api.rs`）、呼び出し・登録・T_DATA（`mod.rs`）、handle の表（`heap/handles.rs`）は safe。

**この層には、Rust の外にも検査されないコードがある**: `cext/gcext.c`（約 2,700 行の C）と、拡張そのもの。拡張は渡された番地に何でも書けるので、読んだ時点で garuby のメモリ安全性は拡張を信じることになる（CRuby と同じ）。`gcext.c` には object の配置を書かず、heap の中は必ず `api.rs` の関数で触る。

番号はコードのコメント（`// unsafe N:`）と同じ。

| # | 場所 | 操作 | なぜ safe Rust で書けないか | safe な代わりの案 | 代償 |
|---:|---|---|---|---|---|
| 1 | `unsafe extern "C" { gcx_* }` | gcext.c の関数の宣言 | 外部関数の宣言 | 無し（C の拡張を呼ぶ以上要る） | — |
| 2 | `init` | 関数の表を C に渡す | FFI。番地を C が持ち続ける | `rb_*` ごとに `#[unsafe(no_mangle)]` で公開する | A: 約 65 個の `unsafe` の属性になる |
| 3 | `enter` | 拡張の関数を呼ぶ | Rust がコンパイルしていないコードの呼び出し | — | — |
| 4 | `vm` | `&mut *p` で VM を得る（C から呼ばれた関数） | 生ポインタの参照外し。J4a と同じ立場 | thread-local の `RefCell<Vm>` | A: `run` の `&mut self` と両立しない（J4a と同じ） |
| 5・6 | `words`・`bytes` | C の（番地、長さ）を slice に | C のメモリ | 1 語ずつ C の関数で読む | A: 引数 1 つごとに C の呼び出し。`unsafe` は 1 のまま残る |
| 7 | `read` | 登録された C の変数と、C の stack の語を読む | Rust のオブジェクトではないメモリ | frame が受け取った handle を全部記録し、抜けるまで生かす（最初の設計） | M: 1 回の長い呼び出しで捨てた object が全部残る（docs/cext.md 1.2） |
| 8 | `mark_running_stack` の `asm!` | callee-saved の register を読む | asm | C の `__builtin_unwind_init` | A: C の側に移るだけ |
| 9 | `tracer` | 回収中の `Collector` を得る（`rb_gc_mark`、`dmark` の中の型と struct の読み取り） | 生ポインタの参照外し | `dmark` に list を作らせ、戻ってから印を付ける | A: 印ごとに 1 語の追加と `Vec` の伸び。可能だが、得るものは `unsafe` 1 つ |
| 10・15 | `trace`・`free` | 拡張の `dmark` / `dfree` を呼ぶ | #3 と同じ | — | — |
| 11・12・13 | `open`・`symbol` | `dlopen`・`dlerror`・`dlsym` | FFI | `libloading` crate | A: `unsafe` が crate の中に移るだけ |
| 14 | `swap` | C の thread-local 3 つ（いちばん内側の setjmp、`rb_exec_recursive` の列、`rb_io_t` の写しの列）を入れ替える（Fiber の切り替え） | FFI | — | — |

### 6.1 守らせていること / いないこと

検査している: 壊れた VALUE・死んだ object の VALUE（世代の照合、panic）。String / Array / Hash でないものをそうとして使うこと（panic）。C と Rust の関数の表のずれ（読み込み時に名前を全部比べる。型のずれは見えない）。garuby 用でない `.so`（印の symbol）。`dmark` / `dfree` の中の API（止める）。

検査していない（決まりとして守る）こと:

1. **longjmp は Rust のフレームをまたがない**: 飛ぶのは `gcext.c` の `jump` だけで、行き先はいちばん内側の `setjmp`。Rust から C へ入る所は `gcx_enter` だけで、必ず `setjmp` する。拡張が自分で `longjmp` する形は守れない。
2. **api.rs の関数は、番地で受け取ったものを戻る前に読み終える**（#5・#6 の slice を持ち越さない）。
3. **C が呼び出している間、Rust は VM を触らない**（#3・#4。J3・J4 と同じ）。
4. **拡張の作った thread から `rb_*` を呼ばない**: thread-local が無いので止まる（検査になっている）。

### 6.2 確かめたこと

- `cext/test/run.sh`: docs/cext.md と docs/tests.md。わざと壊した版の結果は docs/tests.md「検出力の記録」。
- Miri では流していない（C を呼ぶ）。
