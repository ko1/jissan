# garuby: control frame stack（設計）

目標 1「control frame stack」（`docs/current_goals.md`、user 2026-11-27）の設計。いま Ruby の 1 呼び出しは `Vm::run` の Rust の 1 再帰で、深さ 10,000 で SystemStackError にし、1 GB のスタックのスレッドで動かしている。これを、Ruby のフレームを VM が持つ列（control frame stack、以下 cfs）に置き、Ruby から Ruby への呼び出しと戻りで Rust が再帰しない形にする。backtrace・非局所脱出・Fiber・将来の deopt の土台。

control frame stack は garuby の VM のもの（JISSAN / BASSAN には何も足さない。BASSAN の命令も変えない）。

状態: **設計（2026-11-27、lead / user の確認待ち）**。実装はまだ無い。

## 0. いまの形（2211488）

- `run(id, base, fr)` が 1 関数を 1 回の Rust の呼び出しで走らせる。`Frame`（`blk`・`home`・`is_home`・`own`・`method`・`cref`）は値渡しで `slow_op`・`call_site`・`catch` に回る。`pc`・`base`・`ops` は `run_body` の局所変数。
- 呼び出し: `slow_op`（`Op::Send`）→ `call_site` → `invoke`（`Method::Func`）→ 引数を callee のレジスタに置き、`enter`（`depth`）、`next_frame`（serial）、`homes.push`、`run` を再帰で呼ぶ。戻り値は Rust の戻り値。
- 例外・`break`・`return` は `Result` の `Err`（`RubyError`、`Jump`）で Rust のフレームを 1 つずつ戻る。各 `run` が `catch` で自分の handler を探し、無ければ backtrace に 1 段足して `Err` を返す。`break` は block を積んだ `call_site` が、`return` は `is_home` の `run` が値に変える。
- GC の root: `regs[..sp]`（`run` が `sp` をフレームの終わりに上げ、戻ると下げる）、`blocks`、定数など（docs/gc.md）。

基準（この worktree、2211488、開発機、`perf stat -e instructions:u`、各 3 回の最小〜最大）:

| bench | 最小 | 最大 |
|---|---:|---:|
| fib | 15,777,872,302 | 15,777,878,498 |
| while | 13,761,242,376 | 13,761,248,522 |
| tak | 30,868,682,697 | 30,868,687,953 |
| gcd | 28,656,490,135 | 28,656,496,660 |

fib（`fib(24)` を 150 回 = 約 2,251 万呼び出し）は 1 呼び出しあたり約 700 命令。`perf record`（instructions:u のサンプル、1 回）で `run_body` 59 %・`invoke` 24 %・`slow_op` 14 %・`class_of` 3 %。

## 1. フレームの中身と置き場所

### 1.1 `Vm::frames: Vec<CFrame>`

Ruby のフレーム（メソッド・ブロック・lambda・クラス本体・トップレベル）と builtin のフレームを 1 つずつ積む。

```rust
struct CFrame {
    func: FuncId,       // builtin のフレームは NO_FUNC
    base: u32,          // self のレジスタ（regs の添字）。引数は base + 1 ..
    pc: u32,            // 呼び出し中に戻る pc（呼び出した op の次）。走っているフレームの pc は run の局所変数
    dst: u32,           // 戻り値を書く呼び出し元のレジスタ（regs の添字）
    blk: Blk,           // いまの Frame::blk（yield が呼ぶ block）
    own: Blk,           // いまの Frame::own（ブロック自身の handle、break の宛先）
    cref: Cref,
    flags: u32,         // 下の表
    method: (ClassId, Sym),  // NO_CLASS なら無し（いまの Option<(ClassId, Sym)>）
    home: u64,          // いまの Frame::home（return が抜けるフレームの serial）
}                       // 48 バイト
```

| flag | 意味 |
|---|---|
| `ENTRY` | Rust から入ったフレーム（`run` の 1 回の呼び出しの底）。これが戻ると `run` が Rust に戻る。YARV の `VM_FRAME_FLAG_FINISH` |
| `IS_HOME` | いまの `Frame::is_home`（メソッド・lambda） |
| `PUSHED` | 呼び出し元が block literal / `&b` を `blocks` に積んでこのフレームに渡した。戻るときに `blocks` を `blk` まで切り詰め、`break`（tag = `blk`）の宛先になる |
| `CLASS_BODY` | クラス本体（戻るときに `default_visibility` を切り詰める。下の 2.4 の段では入れない） |
| `BUILTIN` | builtin のフレーム（`method` が名前、`base` が `Args::at`） |

- `self` はいまどおり `regs[base]`、環境は `regs[base + nregs]`（ブロックの outer env も）。**フレームはヒープ値を持たない**（`blk` / `own` は `blocks` の添字、`home` は serial、`method` / `cref` は表の添字）。GC が新しく見る所は無い（7 章）。
- `pc` は呼び出し元のフレームだけが持つ（呼び出す時に 1 回 store）。走っているフレームの `pc`・`base`・`ops` は `run` の局所変数のまま（毎 op の store は増やさない）。
- `dst` は callee のフレームに置く（戻る時に `regs[f.dst] = v` の 1 store。呼び出した op を読み直して宛先を decode するより安い）。
- 消すもの: `Frame`（の値渡し）、`Vm::homes`（`IS_HOME` のフレームを探す。いまも線形）、`Vm::depth`（`frames.len()`）、`caller_home`（`frames` の上から builtin でない最初のフレームの `home`）。`Vm::frames: u64`（serial のカウンタ）は名前を `frame_serial` に変えて残す（Proc の `return` が抜けたメソッドかの判定に、使い回されない番号が要る）。

### 1.2 レジスタの列

`Vm::regs` はいまのまま使う。callee の `base` は caller の `top`（`base + nregs + nenv`）、builtin が呼ぶものは `Args::top()` から、という置き方は変えない。YARV の VM stack（値は下から、control frame は上から伸びる 1 本の領域）のように 1 本にまとめることはしない: `Vec<Value>` と `Vec<CFrame>` の 2 本の方が、型が分かれて境界チェックも Rust の安全な添字のまま（`unsafe` を増やさない）。

## 2. 呼び出しと戻り

### 2.1 `run` の形

`run` は「`frames` の一番上（`ENTRY` の付いたフレーム）から走り、`ENTRY` のフレームが戻ったら Rust に戻る」関数になる。

```rust
fn run(&mut self) -> Result {          // 呼ぶ側が ENTRY のフレームを積んでから呼ぶ
    reload!();                          // frames.last() から id, base, pc, ops, env, top、sp = top
    loop {
        let op = ops[pc]; pc += 1;
        match op {
            ...                         // いまの単純な op はそのまま
            Op::Return(v) => {
                let x = reg!(v);
                if self.pop_frame(x) { return Ok(x) }   // ENTRY: Rust へ
                reload!(); continue;                    // 呼び出し元の pc から続ける
            }
            _ => {}
        }
        match self.slow_op(op, id, base, top, pc) {
            Ok(false) => {}
            Ok(true) => reload!(),      // フレームを積んだ（将来は Fiber の切り替えも）
            Err(e) => match self.unwind(e, pc - 1) {    // 3 章
                Ok(()) => reload!(),    // handler（pc は frames.last().pc）か、値を受け取った呼び出し元
                Err(r) => return r,     // ENTRY を越えた: Rust へ
            },
        }
    }
}
```

- `slow_op` は `Frame` を引数に取らず、要る op（block literal の send、yield、`Defined`、定数など）だけ `frames.last()` から読む。代わりに `pc` を受け取り、フレームを積む時に呼び出し元の `CFrame::pc` に入れる。
- `pop_frame(x)`: `let f = frames.pop()`、`if f.flags & (ENTRY|PUSHED|CLASS_BODY) != 0 { 冷たい関数へ }`、`regs[f.dst] = x`。`sp` は `reload!` が呼び出し元の `top` に戻す。
- `Op::Send` / `Op::Super` が `Method::Func` を見つけた時（inline cache の当たりも外れも）: `call_site` が block を積み、`invoke` の前半（引数の検査と配置、nil の fill、`*rest`）を「フレームの用意」として行い、`CFrame` を積んで `Ok(true)`。builtin・attr はいまどおりその場で呼び、値を `regs[base + d]` に書いて `Ok(false)`（`blocks` の切り詰めと `break` の判定は、builtin の時だけ `call_site` に残る）。
- `Op::InvokeBlock`（`yield`）も、`&:sym` でない block なら同じくフレームを積む（`block_args_slow` の配置・`to_ary` の呼び出しは、いまどおり積む前に Rust で）。
- まれな Ruby の呼び出しは、当面は入れ子の `run`（Rust の再帰）のまま: クラス本体（`DefineClass` / `SingletonClass`）、演算子の再定義・Fixnum でない演算（`binary`）、`ToS` の `to_s`、`checkmatch` の `===`、`to_ary`、`method_missing`。どれも cfs に積むことはできる（`CLASS_BODY` のように戻りの後始末を flag にする）が、呼び出しの経路を太らせないことを先にする。

### 2.2 inline cache の当たる経路の命令数（見積もり、未計測）

いまの経路から無くなるものと増えるもの（x86-64、LTO の release を想定した数え方。`perf annotate` で 1 つずつ数えてはいない）:

| | 無くなる | 増える |
|---|---|---|
| Rust の呼び出し | `invoke`・`run`（`run_body`）の prologue / epilogue（callee-saved の push / pop、スタックの確保）約 25〜30、`Result` の受け渡しと `?` の分岐 約 6 | — |
| フレームの記録 | `homes.push` / `pop` 約 8、`depth` の検査・増減 約 4、`sp` の退避と復帰 約 4、`Frame` の値渡し（slow_op への 40 バイトのコピー）約 6 | `CFrame` の push（容量の検査と 48 バイトの store）約 12、呼び出し元の `pc` の store 1、深さの検査（`frames.len()`）約 2 |
| 局所変数 | `run_body` の入口の `code` / `ops` / `env` / `top` の計算（再帰のたびに同じ） | callee の `reload!`（`frames.last()`、`codes[id]`、`ops`、`env`、`top`、`sp`）約 12、戻りの `pop_frame` と呼び出し元の `reload!` 約 18 |

差し引き −20〜+10 命令/呼び出し（fib の約 700 命令/呼び出しの −3 %〜+1.5 %）と見る。`reload!` は入口の計算と同じ量なので、実際の差は「Rust の呼び出しの prologue / epilogue と `homes` / `depth` / `sp` の後始末」対「`CFrame` の push / pop」でほぼ決まる。**これは見積もりで、実装の各段で命令数を測って確かめる**（6 章の予算）。

`slow_op` の大きな match を通ってから `Op::Send` に来る形は変えない（`run` に `Send` を置くと、6c1d403 のようにホットな変数がスタックに落ちる恐れ）。`Op::Send` を `slow_op` の外の専用の `#[inline(never)]` 関数に出して `slow_op` の prologue を省く手は、cfs が入った後に別に測る（いまの範囲では入れない）。

## 3. builtin との境目

### 3.1 Rust から Ruby を呼ぶ（入れ子の `run`）

`yield_block`・`Vm::send` 系・`call_proc` / `call_proc_with`・`call`（クラス本体など）は、いまどおり Rust の関数で、Rust の再帰が残る。そのとき cfs の上では:

1. callee のフレームを `ENTRY` を付けて積む（`dst` は使わない）。`sp` を退避する。
2. `run()` を呼ぶ。この `run` は、自分の積んだ `ENTRY` のフレームが戻るか、例外がそれを越えるまで回る。中から呼ばれる Ruby のメソッドは同じ `run` の中でフレームを積む（Rust は再帰しない）。
3. `run` が戻ったら `sp` を戻す。

cfs の上では `[... Ruby のフレーム][builtin のフレーム（BUILTIN）][ENTRY のフレーム][Ruby のフレーム...]` の並びになる。`BUILTIN` のフレームの上に `ENTRY` があることが「Rust のフレームが挟まっている」印（Fiber の判定にも使う、5 章）。入れ子の深さ（`native_depth`）は別に数える（4 章）。

### 3.2 builtin のフレーム

`invoke` の `Method::Builtin` で `BUILTIN` のフレームを積み、builtin が戻ったら降ろす（CRuby も cfunc のフレームを積む: `vm_call_cfunc_with_frame`）。これで:

- raise の時点の cfs から backtrace が作れる（`Array#each` などの段が、例外が抜けてきたかどうかに依らず入る）。
- `caller_home`・`Kernel#block_given?`（呼んだ側のフレームの `blk`）が `frames` から読める。`homes` が要らなくなる。
- 費用: builtin の呼び出し 1 回に push / pop で約 15 命令（見積もり）。fib / tak / while / gcd は builtin を呼ばないので変わらない。builtin の多いベンチ（rubyharness の `array_access.rb` など）で測り、重ければ「入れ子の `run` に入る時だけ、呼んだ builtin の名前を `ENTRY` のフレームに書く」（`invoke` で `Vm` の 1 フィールドに名前を store するだけ）に替える。→ 8 章で決めてほしいこと。

### 3.3 builtin の書き方（`Args`）は変えない

`Args { at, argc, blk, kw }`、`Args::top()`、`vm.recv(&a)` / `vm.arg(&a, i)`、`vm.yield_block(&a, ..)`、`vm.send(.., a.top())`、`push_root` / `root` / `pop_root` はそのまま。builtin の側の変更は無いので、bi-1 のマージとの順序の制約は無い（`caller_home()` は名前と意味を保ったまま中身だけ `frames` を読む形にする）。
todo の「builtin からの呼び出し（`builtin_top`）」は、もう `Args::top` になっていて（`grep builtin_top` が 0 件）、この設計でも `Args::top` のまま。

ただし Fiber を (b) にするなら（5 章）、**Fiber の中でブロックを呼んで中断する builtin**（Optcarrot では `Integer#step`）は prelude（Ruby）で書く必要がある。bi-1 が `Integer#step` を Rust で足しているなら、lead に順序を決めてほしい（Rust のまま入れて、Fiber の段で prelude に移す、でもよい）。

## 4. 例外・`break`・`return`・`ensure`

例外・`break`・`return` は、いまどおり `RubyError`（`Jump` 付きを含む）で表す。違いは、Rust のフレームではなく cfs のフレームを 1 つずつ巻き戻すこと。

`unwind(e, pc)`（`#[cold] #[inline(never)]`）:

```
loop {
    f = frames.last()                       // Ruby のフレーム（この run の中の）
    if e が例外で backtrace が空: cfs から backtrace を作る（5 章）
    if f の handler が pc にある: 例外の値を handler のレジスタに入れ、f.pc = handler の pc; return Ok   // ensure も rescue も同じ
    if e が return で f が IS_HOME かつ f.home == tag: f を値 v で戻す（pop_frame と同じ。ENTRY なら Rust へ Ok(v)）
    f を降ろす（PUSHED なら blocks を切り詰める）
    if e が break で f が PUSHED かつ f.blk == tag: 値 v を f.dst に書き、呼び出し元を f の呼び出しの次から続ける; return Ok
    if f が ENTRY: return Err(e)            // Rust へ。上の builtin / call_site / 外の run が続きを扱う
    pc = 呼び出し元の pc - 1                 // 呼び出した op の handler を見る
}
```

- いまの `catch` と同じ判定を、フレームの列の上で回すだけ。`ensure` はいまどおり「何でも受ける handler」（`Jump` も受けて、最後に投げ直す）なので、`break` / `return` が `ensure` を通る順もいまと同じ。
- **builtin の境目を越えるとき**: `ENTRY` のフレームを降ろしたら `run` が `Err(e)` を返す。Rust の側（builtin、`yield_block` を呼んだもの）はいまどおり `?` で返し、`invoke` が `BUILTIN` のフレームを降ろし、外の `run` の `slow_op` → `unwind` が続きを巻き戻す。`each` のような builtin に渡した block の `break` は、いまどおり `call_site` が builtin の戻りで値に変える（tag は `blocks` の handle）。
- `return` の orphan の判定（`Op::NonlocalReturn`）は `homes` の代わりに `frames` の `IS_HOME` を後ろから探す（いまと同じく線形。todo「`return` の orphan 判定が線形」はそのまま残る）。
- Proc / lambda の `call`（`call_proc_with`）は入れ子の `run` のまま。lambda の `break` / `return` の扱いは変えない。

## 5. backtrace

raise の時点の cfs から作れる。

- 例外が最初に `unwind`（Ruby の op が投げた）か `invoke` の builtin の `Err` の道（builtin が投げた。`BUILTIN` のフレームを降ろす前）に来た時、backtrace が空なら cfs を上から下まで読んで作る。この時点ではまだどのフレームも降ろしていないので、raise の時点の列そのもの。
  - Ruby のフレーム: `(func, method, 行)`。行は一番上が `pc`、ほかは `CFrame::pc - 1` の `Code::lines`。
  - builtin のフレーム: `(method, 呼び出し元の行)`（CRuby と同じく呼んだ側の行）。`raise` と既定の `method_missing` の段は出さない（いまと同じ）。
- 1 段は `Place { label: String, .. }` ではなく `(FuncId, (ClassId, Sym), file, line)` の生の値で持ち、表示する時に `Object#foo` / `block in ...` を作る（todo「backtrace の段を例外ごとに String で作る」も片付く）。
- すでに backtrace のある例外を `raise e` で投げ直したら、作り直さない（CRuby master で確かめた: 別のフレームで投げ直しても最初の backtrace のまま）。
- いまの「例外が抜けてきたフレームだけ」（todo「例外の表示」）は直る。`Exception#backtrace` / `$@` は、この値を Array of String にする builtin を足せば出せる（今回の範囲では足さない）。
- prelude（`<internal:prelude>`）で書いたメソッドの段の表示は、CRuby master の `<internal:...>` と同じく「呼び出し元の file:line と `Integer#times` のような名前」にする必要がある（CRuby master: `1.times { raise }` の backtrace は `-e:1:in 'Integer#times'`）。いまの garuby がどう出しているかは、実装の段で確かめる。

## 6. SystemStackError と深さ

- **フレームの数**: `frames.len()` が `MAX_FRAMES` を超える push は SystemStackError（積む前に検査。`enter` の代わり）。値は 10,000（いまの `MAX_DEPTH` と同じ）。数えるのは cfs のフレーム全部（builtin のフレームを含む）。CRuby master はメソッドだけの再帰で 11,913 段、`1.times { 再帰 }` で 3,971 段、`[1].each { 再帰 }` で 4,095 段（この機械で確かめた、1 回）。garuby は前者で 10,000 段、後者は 3 フレーム/段なので 3,333 段になる。
- **Rust の再帰**: 残るのは入れ子の `run`（builtin から Ruby、まれな op）だけ。入れ子 1 段には少なくとも builtin（か slow_op）と Ruby のフレームが 1 つずつ要るので、深さは `MAX_FRAMES / 2` で抑えられる。それとは別に、入れ子の `run` に入る時にネイティブスタックの使用量を調べ（スレッドの入口と今の局所変数のアドレスの差。参照を整数にするだけで `unsafe` は要らない）、上限を超えたら SystemStackError にする（Rust のスタックが溢れて SIGSEGV で落ちる道を塞ぐ）。
- **1 GB のスタックのスレッド**: スレッドは残す（main スレッドの大きさは `ulimit -s` で変わるので、大きさを自分で決められるスレッドで走らせる）が、大きさは「入れ子 1 段のバイト数（実装の段で測る）× 5,000 × 余裕 2 倍」に縮める。見込みは 64 MB 以下。Ruby から Ruby の再帰はネイティブスタックを使わないので、深さ 100,000 の再帰も 10,000 で SystemStackError になるだけで、Rust のスタックの大きさには関わらない。

## 7. GC

- root はいまと同じ: `regs[..sp]`、`blocks` の `self_v` / `env`、定数・グローバル・クラスの変数、`Vm::roots`、割り当て中のオブジェクト。`sp` は「一番上のフレームの終わり」（`reload!` が設定）か「builtin の引数の終わり」（`invoke` が設定）で、いまの規則と同じ意味。
- `CFrame` はヒープ値を持たない（1.1）ので、フレームの列は走査しない。フレームの `self` と引数はレジスタにある。
- docs/gc.md の決まり（割り当て・呼び出しをまたいでヒープ値を Rust の変数に持たない）は変わらない。むしろ、インタプリタが Rust の局所変数に持っていた `Frame` が無くなる（もともとヒープ値は無かった）。フレームの用意（引数の配置 → nil の fill → `*rest` の割り当て）の順もいまの `invoke` と同じ。
- `GARUBY_GC_STRESS=1` で、深い再帰・例外・`break`・`ensure`・builtin から block への入れ子を流して確かめる（各段の自前テスト）。
- docs/gc.md は、`run` が `sp` を上げ下げする書き方（「the frames (`run` sets `sp` ...)」）を、設計が確認された後に直す。

## 8. Fiber（今回は実装しない。この設計で書けることを示す）

Optcarrot（docs/optcarrot.md #19）: `PPU#run` が `Fiber.new { main_loop }` を `resume` し、`main_loop` は `341.step(589, 8) do … wait_two_clocks … end` の中（builtin `Integer#step` が呼んだ block の中）から `Fiber.yield` する。CRuby master で `-f 60` を流すと `resume` 5,333 回・`Fiber.yield` 5,332 回（1 フレームに約 89 往復。この機械で 1 回、`Fiber#resume` と `Fiber.yield` を prepend で数えた）。

Fiber ごとに要る状態: `regs`・`frames`・`blocks`・`sp`・入れ子の `run` の数。これらは全部 `Vec` と整数なので、`Vm` の中の 1 つの構造体（CRuby の `rb_execution_context_t` にあたる）にまとめ、切り替えは `std::mem::swap`（数十命令）でできる。問題は Rust のフレームが挟まっている時だけ。

| | (a) Fiber ごとに OS のスレッド | (b) block を呼ぶ builtin を prelude で書く（cfs だけで切り替え） | (c) block を呼ぶ builtin を継続の形で書く |
|---|---|---|---|
| 仕組み | Fiber ごとにスレッドを 1 つ作り、`Vm` を受け渡す（中断する側が `std::mem::replace` で自分の `&mut Vm` の中身を空の `Vm` と入れ替えて channel で送り、戻ってくるのを待つ）。走るスレッドは常に 1 つ | `Fiber#resume` / `Fiber.yield` を `Method` の特別な種類にして `call_site` が状態を swap し、`slow_op` が `Ok(true)`（`reload!`）を返す。Fiber の中の cfs に `ENTRY`（Rust のフレーム）が無い時だけ中断できる | builtin が「この block をこの引数で呼んで、結果をこの状態で返して」と interpreter に頼み、cfs のフレームとして走る（Lua の `lua_callk` の形） |
| Rust のフレームを挟んだ中断 | できる（CRuby と同じ） | できない: FiberError（「garuby では builtin の中から yield できない」と分かる文言）。Optcarrot の `Integer#step` などは prelude に移す | できる（継続の形で書いた builtin だけ） |
| `unsafe` | 増えない（std のスレッドと channel） | 増えない | 増えない |
| GC の root | 中断中の Fiber の `regs` / `blocks`（Vm の表に置く）。中断中のスレッドの Rust のスタックにはヒープ値が無い（docs/gc.md の決まり）ので moving GC でよい。ただし決まりの破れは「別のスレッドで GC が動いた後」に初めて出るので、STRESS の網にかかりにくい | 中断中の Fiber の `regs` / `blocks`。Rust のスタックは関わらないので moving GC と何も衝突しない | (b) と同じ |
| 切り替えの費用 | スレッドの受け渡し（futex で 2 回の context switch。µs の桁と見込む、未計測）。Optcarrot の 1 秒 60 フレームなら約 5,300 往復/s | `Vec` の swap と `reload!`（数十命令） | (b) と同じ |
| ほかの代償 | `Vm` を `Send` にする（`out: Box<dyn Write + Send>`、`Program` を `'static` に）。中断したまま捨てられた Fiber のスレッドの片付け（Ruby の GC と連動させるか、終了時まで残す）。Fiber ごとにスレッドとネイティブスタック | block を呼ぶ builtin（`Integer#times` / `step` / `upto`、`Array#each` など）を Ruby で書く: 「builtin を増やさない」方針とは別（置き場所を変えるだけ）。CRuby master も `Integer#times`・`Array#each`・`Kernel#loop` を Ruby（`<internal:...>`）で書いている。Rust の時より速くなる見込み（入れ子の `run` の出入りが無くなる）だが、未計測 | 対象の builtin を全部書き直す。Rust の状態機械は読みにくい |

**案: (b)**。理由: control frame stack の目的そのもの（Ruby のフレームを Rust のスタックから離す）を Fiber に使えて、`unsafe` も GC の新しい前提も要らない。Optcarrot で要るのは、Fiber の中で block を呼んで中断する builtin（`Integer#step`、ほかに `main_loop` が使う繰り返し）を prelude にすることだけ。(a) は「builtin の中から yield する」プログラムが出てきた時の後ろ盾として残す（そのときに切り替えの時間を sp4 で測って決める）。(a) と (b) は同じ Fiber に混ぜられない（Fiber を作る時にどちらで走るかが決まる）。

この設計のうち Fiber のための部分: `ENTRY` の印（中断できるかの判定）、`slow_op` が `Ok(true)` で「フレームが変わった」を伝える道、ヒープ値を持たない `CFrame`、Fiber の状態の swap でまとめられる `regs` / `frames` / `blocks` / `sp`。

## 9. deopt

`CFrame` は `(func, pc, base)` とレジスタの組で、JIT のコードが side exit で interpreter のフレームを作り直す（design.md 9 の `DeoptPoint { resume_pc, live_values, frames }`）時は、レジスタに値を書いて `CFrame` を積み、`run` に入るだけになる。インライン化したメソッドのフレームを作り直すのは、複数の `CFrame` を積むこと。

## 10. 性能の予算

- fib / tak（Ruby から Ruby の呼び出しが大半）の命令数を、いまより増やさないのが目標。見積もりは 2.2 の −3 %〜+1.5 %。
- **止める条件**: どの段でも fib か tak が +2 %（基準の最大値から）を超え、その段の中で戻せない時は、実装を止めて報告する。
- while（呼び出しなし）は `run` の大きさの変化だけを見る（`Op::Return` の分岐が増える分）。+1 % を超えたら同じく止める。
- gcd は呼び出しと while の両方。
- builtin のフレーム（3.2）は、fib / tak / while / gcd では呼ばれない。builtin の多い rubyharness のベンチ（`array_access.rb`・`aryidx.rb`・`block.rb`）の命令数を段の前後で並べて出す。

## 11. 兄弟の実装・YARV との比較

- **YARV**（`vm_core.h` の `rb_control_frame_t`）: `pc`・`sp`・`iseq`・`self`・`ep`・`block_code`・`jit_return` の 7 語（56 バイト）。VM stack の 1 本の領域に、値は下から、control frame は上から積む。cfunc もフレームを積む。`VM_FRAME_FLAG_FINISH` のフレームが戻ると `vm_exec` を抜ける（この設計の `ENTRY`）。例外は `throw` 命令と catch table、C のフレームを越えるのは `EC_JUMP_TAG`（setjmp / longjmp）。garuby では longjmp の代わりに `Result` の `Err` が Rust のフレームを戻る。
  - garuby との違い: `self` はレジスタ（`regs[base]`）、`ep` はレジスタの outer env、`block_code` は `blk`（`blocks` の添字）。`sp` はフレームごとに持たない（レジスタの数は関数ごとに決まっていて、`top` は `base + nregs + nenv` で出る）。
- **ASTrust（saruby）**・**ASTro（koruby）**: どちらも AST の評価が Rust / C の再帰で、`Frame` / `Block` はマシンスタックに置く（ASTrust の docs/gc.md「`Block` and `Frame` structs live on the machine stack」）。Fiber は saruby がマシンスタックの切り替え（`fiber_os.rs`、`unsafe` を含む行が 23）で持つ。garuby は兄弟と違い、VM の持つフレームの列にする（design.md 11.2「VM continuation」の側）。マシンスタックの切り替えは `unsafe` を増やさない決まりで採れない。

## 12. 実装の段（確認された後）

各段で commit し、`cargo build --release` / `cargo test --workspace`（警告 0）、関係する自前テスト（通常と `GARUBY_GC_STRESS=1`）、命令数（fib / while / tak / gcd、各 3 回）、深い再帰（10,000 / 100,000、深い再帰の中の例外・`break`・`ensure`）を CRuby master と比べる。

1. **フレームの列を入れる（再帰はまだ残す）**: `CFrame` を `run` の出入りで push / pop し、`Frame` の値渡し・`homes`・`depth` を `frames` に置き換える。挙動は変えない。命令数の変化を見る（`homes` と値渡しが消える分）。
2. **Ruby から Ruby の send / super を再帰なしに**: `Op::Send` / `Op::Super` の `Method::Func` で積んで `Ok(true)`、`Op::Return` で降ろす。`unwind` を cfs の上のループにする。入れ子の `run` は `ENTRY` で。
3. **`yield` を再帰なしに**: `Op::InvokeBlock`（`&:sym` 以外、lambda を含む）。
4. **builtin のフレームと raise の時点の backtrace**: 3.2 と 5 章。`caller_home` を `frames` から。
5. **深さ**: `MAX_FRAMES` とネイティブスタックの検査、スレッドのスタックを縮める。

## 13. lead / user に決めてほしいこと

1. Fiber は (b)（block を呼ぶ builtin を prelude に。Rust のフレームを挟んだ `Fiber.yield` は FiberError）でよいか。(a) を最初から選ぶか。
2. builtin の呼び出しでもフレームを積むか（3.2。builtin 1 回あたり約 15 命令の見込み、正しい backtrace・`caller_home`・`block_given?` の土台）。積まない案は「入れ子に入る時だけ名前を残す」。
3. `MAX_FRAMES` を 10,000（いまと同じ値、builtin のフレームも数える）にしてよいか。CRuby の段数（11,913 / 3,971）に近づけたいか。
4. 予算（10 章）: fib / tak +2 %・while +1 % を止める線にしてよいか。
5. bi-1 との順序: builtin の ABI（`Args` など）は変えない。`Integer#step` を prelude に移すのは Fiber の段でよいか（3.3）。

## 14. 確かめたこと / 確かめていないこと

確かめた:
- 基準の命令数（0 章の表。この worktree の 2211488 を release でビルドして各 3 回）。fib の `perf record` の関数ごとの割合（1 回）。
- CRuby master の SystemStackError までの段数（11,913 / 3,971 / 4,095、1 回ずつ）、`f(10000)` が通り `f(100000)` が `stack level too deep` になること。
- CRuby master の backtrace: 投げ直した例外は最初の backtrace のまま、`Array#each` / `Integer#times` / `Kernel#then` の段は呼び出し元の行と名前で出る。
- Optcarrot の Fiber の往復の回数（CRuby master、`-f 60` で `resume` 5,333 回、1 回）。
- builtin（`builtins.rs`・`array.rs`・`hash.rs`・`proc.rs`）が `vm.regs` / `vm.sp` を直接触らないこと（`grep`）。`unsafe` は `grep -rn unsafe crates/*/src` で 5。

確かめていない:
- 2.2 の命令数の見積もり全部（実装の各段で測る）。
- builtin のフレームの費用（3.2）、入れ子の `run` 1 段のネイティブスタックのバイト数（6 章）。
- (a) のスレッドの受け渡しの時間、(b) で prelude にした `Integer#step` などの速さ。
- いまの garuby が prelude のメソッドの段を backtrace にどう出しているか。
