# garuby: control frame stack（設計）

目標 1「control frame stack」（`docs/current_goals.md`、user 2026-11-27）の設計。いま Ruby の 1 呼び出しは `Vm::run` の Rust の 1 再帰で、深さ 10,000 で SystemStackError にし、1 GB のスタックのスレッドで動かしている。これを、Ruby のフレームを VM が持つ列（control frame stack、以下 cfs）に置き、Ruby から Ruby への呼び出しと戻りで Rust が再帰しない形にする。backtrace・非局所脱出・Fiber・将来の deopt の土台。

control frame stack は garuby の VM のもの（JISSAN / BASSAN には何も足さない。BASSAN の命令も変えない）。

状態（2026-11-27）: 設計は lead / user が確認した（13 章。Fiber は 8 章の saruby 式に決まり、fiber-1 で実装した: 8.7）。実装は 12 章の段 1〜5 が済み（段 2 と 3 は 1 つの commit）。段 4 の builtin のフレームの費用は見積もりを超えたが、user の判断でそのまま（3.2、13 章の 6）。

この文書の `CFrame` はコードでは `Frame`（`vm.rs`、旧 `Frame` を置き換えた）。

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
| `CLASS_BODY` | クラス本体（戻るときに `default_visibility` を切り詰める）。**入れていない**: クラス本体はいまも入れ子の `run`（2.1） |
| `BUILTIN` | builtin のフレーム（`method` が名前、`base` が `Args::at`） |

- `self` はいまどおり `regs[base]`、環境は `regs[base + nregs]`（ブロックの outer env も）。**フレームはヒープ値を持たない**（`blk` / `own` は `blocks` の添字、`home` は serial、`method` / `cref` は表の添字）。GC が新しく見る所は無い（7 章）。
- `pc` は呼び出し元のフレームだけが持つ。走っているフレームの `pc`・`base`・`ops` は `run` の局所変数のまま（毎 op の store は増やさない）。実装では `slow_op` の入口で 1 回 store する（呼び出しの戻り先と、`slow_op` から呼んだ Rust の中で raise された時の backtrace の行の両方に使う）。`run` が自分で持つ単純な op では store しない。
- 実装では 48 バイト（`vm.rs` のテスト `frame_is_48_bytes`）。`method` を `Option` にすると 56 バイトになるので、owner が `NO_CLASS` を「無し」とする（`Frame::method()` が `Option` を返す）。
- `dst` は callee のフレームに置く（戻る時に `regs[f.dst] = v` の 1 store。呼び出した op を読み直して宛先を decode するより安い）。
- 消すもの: `Frame`（の値渡し）、`Vm::homes`（`IS_HOME` のフレームを探す。いまも線形）、`Vm::depth`（`frames.len()`）、`caller_home`（`frames` の上から builtin でない最初のフレームの `home`）。`Vm::frames: u64`（serial のカウンタ）は名前を `frame_serial` に変えて残す（Proc の `return` が抜けたメソッドかの判定に、使い回されない番号が要る）。

### 1.2 レジスタの列

`Vm::regs` はいまのまま使う。callee の `base` は caller の `top`（`base + nregs + nenv`）、builtin が呼ぶものは `Args::top()` から、という置き方は変えない。YARV の VM stack（値は下から、control frame は上から伸びる 1 本の領域）のように 1 本にまとめることはしない: `Vec<Value>` と `Vec<CFrame>` の 2 本の方が、型が分かれて境界チェックも Rust の安全な添字のまま（`unsafe` を増やさない）。

**動かないスタック**（jit-s0、2026-12-22、docs/jit.md 3.2）: 2 本とも、context（`Ctx`）を作るときに容量いっぱいを 1 度だけ確保し（`Ctx::with_stacks` の `Vec::with_capacity`）、以後は再確保しない。JIT のコードが `regs` と `frames` の中のアドレスを呼び出しをまたいで持つため。`regs` の長さは容量の中で伸ばす（`Vm::grow` の `resize`。容量の中なので動かない）ので、使っていない容量は resident にならない。`Ctx::regs_base` / `frames_base` は確保した場所の写しで、debug build は `grow` と `push_frame` のたびに「動いていない」ことを assert する。足りなくなったら SystemStackError（6 章）。`Ctx::default()` は走らない context の置き場所（Fiber の表の空き・root の身代わり）で、容量 0。

### 1.3 `$~`（sem-1、2026-12-23）

`$~` はメソッドのフレームごと（block・lambda・`define_method`・`eval` は、作られたメソッドのものを共有する。Fiber の block は自分のものを持つ）。フレームには場所を足さず、`Vm::matches`（メソッドのフレームの serial → MatchData、無ければ nil）に置く。

- 読み書きのときだけ、フレームを上から見て持ち主を探す（`Vm::match_home`）。builtin のフレームと、呼び出し元の `$~` を設定する core のメソッド（`String#index`、`grep` ほか。`match_is_callers`）は飛ばす（その block からは、そのメソッドの呼び出し元へ）。block は `home`、lambda は `BlockRef::home`（lambda の `Frame::home` は自分の serial なので空いていた欄。`ProcData::home` も同じ）を使う。呼び出しと戻りは何もしない。
- 戻ったフレームの分は、戻るときには消さず、GC が消す: 積まれているフレームと block の `home` の分は root、残りは Proc か Binding（`home` がその serial）に届いたときだけ残す（`trace_dead_matches`。戻ったフレームの分があるときだけ、写した object を見て回る）。singleton class を掃除する GC では全部残す。
- 分かっている違い: lambda の中の block を Proc にして、lambda が戻ったあとに呼ぶと、外のメソッドの `$~` ではなく自分たちだけのものになる（lambda の中で取った `binding` も）。
- 費用は match の側: `=~` 1 回で約 540 命令（メソッドごとに 1 回 match する loop、regexp の約 10 %。GC の分を含む）。block の持ち主は積まれたフレームを下へ探すので、深いところで呼ばれる block の match は深さに比例する。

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
- 費用: 見積もりは builtin の呼び出し 1 回に push / pop で約 15 命令だった。**実測は 23〜25 命令で、見積もりを超えた**（下の表。lead の指示「大きく外れたら止めて報告」で、段 5 の前で止めた）。fib / tak / while / gcd は builtin を呼ばないので関係しない。
  - 内訳（release の逆アセンブル）: 深さの検査（`frames.len()` の load・比較・分岐）、`Vec::push` の容量の検査、フレームのフィールドの store 10 個、長さの store、`pop` の 3 命令ほど。フィールドの store の数がそのまま効いている。
  - 替える案（未実装）: 「入れ子の `run` に入る時だけ、呼んだ builtin の名前を `ENTRY` のフレームに書く」（`invoke` で `Vm` の 1 フィールドに名前を store するだけ、1〜2 命令の見込み）。backtrace に builtin の段を出せるのは、builtin が Ruby を呼び返した時と builtin 自身が raise した時だけになるが、どちらも今の backtrace の作り方で足りる（builtin が Ruby を呼ばずに戻った後は、その builtin は backtrace に要らない）。`caller_home` は `frames` の一番上の Ruby のフレームのままでよい。

| 測ったもの（instructions:u、開発機、各 3 回の最小〜最大） | 段 4 の前（31a1a59 + `enter_func` の inline） | 段 4、フレーム 56 バイト | 段 4、48 バイト（ec78f19） |
|---|---:|---:|---:|
| `builtin_call.rb`（`a.size` を 1,000 万回） | 5,451,275,566〜5,886 | 5,681,280,568〜2,176 | 5,701,276,798〜81,462 |
| `builtin_none.rb`（同じ loop で呼び出しなし） | 2,801,268,513〜72,285 | 2,801,270,290〜79,493 | 2,801,269,495〜72,973 |
| builtin 1 回あたりの増分 | — | 23.0 | 25.0 |
| rubyharness `array_access.rb` | 18,829,145,199〜51,118 | 19,519,160,563〜76,987 | 19,579,199,350〜200,282 |
| rubyharness `aryidx.rb` | 384,830,720〜3,289 | 398,686,794〜9,812 | 401,899,981〜2,705 |
| rubyharness `block.rb` | 8,501,666,820〜71,350 | 8,501,667,130〜71,821 | 8,651,667,973〜74,104 |

  `array_access.rb` +3.7 %（56 バイト）/ +4.0 %（48 バイト）、`aryidx.rb` +3.6 % / +4.4 %、`block.rb` ±0 % / +1.8 %。48 バイトにした方が builtin では 2 命令多く、fib / tak / gcd では少ない（10 章の表）。どちらにするかは builtin のフレームを残すかと一緒に決めてほしい（13 章）。

### 3.3 builtin の書き方（`Args`）は変えない

`Args { at, argc, blk, kw }`、`Args::top()`、`vm.recv(&a)` / `vm.arg(&a, i)`、`vm.yield_block(&a, ..)`、`vm.send(.., a.top())`、`push_root` / `root` / `pop_root` はそのまま。builtin の側の変更は無いので、bi-1 のマージとの順序の制約は無い（`caller_home()` は名前と意味を保ったまま中身だけ `frames` を読む形にする）。
todo の「builtin からの呼び出し（`builtin_top`）」は、もう `Args::top` になっていて（`grep builtin_top` が 0 件）、この設計でも `Args::top` のまま。

（取り下げ: 最初の版はここに「Fiber を (b) にするなら `Integer#step` を prelude に移す」と書いていた。Fiber が saruby 式に決まって（8 章）不要になった。）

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

- `throw`（sem-1、2026-12-23）も `Jump`（`JumpKind::Throw`）。`catch` は `Ctx::catches`（Fiber ごと）に tag と番号を積んで block を呼び、その番号の `Jump` が戻ってきたら値にする。`throw` は積まれた tag を内側から探し、無ければ UncaughtThrowError。
- `rescue` の節に式がある handler は、先に `checkmatch ..., jump` で `Jump` かどうかを見て、そうなら節の式を評価せず `===` も呼ばずに投げ直す。`ensure` が `$!` に `Jump` を入れることもない（`set_global $!` が無視する）。
- 処理系の例外の `cause` は backtrace と同時に取る（`fill_backtrace`。object を作るのは handler に入るときで、そのころには `$!` が戻っていることがある）。別の Fiber から来た例外は、投げ直す側の `$!`（`cause_here`）。
- いまの `catch` と同じ判定を、フレームの列の上で回すだけ。`ensure` はいまどおり「何でも受ける handler」（`Jump` も受けて、最後に投げ直す）なので、`break` / `return` が `ensure` を通る順もいまと同じ。
- **builtin の境目を越えるとき**: `ENTRY` のフレームを降ろしたら `run` が `Err(e)` を返す。Rust の側（builtin、`yield_block` を呼んだもの）はいまどおり `?` で返し、`invoke` が `BUILTIN` のフレームを降ろし、外の `run` の `slow_op` → `unwind` が続きを巻き戻す。`each` のような builtin に渡した block の `break` は、いまどおり `call_site` が builtin の戻りで値に変える（tag は `blocks` の handle）。
- `return` の orphan の判定（`Op::NonlocalReturn`）は `homes` の代わりに `frames` の `IS_HOME` を後ろから探す（いまと同じく線形。todo「`return` の orphan 判定が線形」はそのまま残る）。
- Proc / lambda の `call`（`call_proc_with`）は入れ子の `run` のまま。lambda の `break` / `return` の扱いは変えない。

### 4.1 クラス本体から外へ出る `break`・`next`・`redo`・`return`（sem-3、2026-12-24）

`while c; class C; break; end; end` や `a.each { class C; next 1; end }` の `break`・`next`・`redo` は、クラス本体（別の関数、入れ子の `run`）の外のループ・ブロックに効く。`class << self` の中の `return` は、外のメソッドから戻る（`class C` の中の `return` は CRuby でも SyntaxError、`class << x` の中の `break` も）。

VM には何も足さず、コンパイラだけで書き換える（`compile.rs` の `Exit`・`leave`・`class_exits`）:

- 外へ出るジャンプ（自分のループ・ブロックの中のものは除く）を持つクラス本体は、値の代わりに Array を返す。ふつうの終わりは `[値]`、ジャンプは `[値, ..]` の、そのジャンプの番号（`Exit`: 1 から順に `break`・`next`・`redo`・`return`）の所が `true`。ジャンプの前に、本体の中の `ensure` を、メソッドの `return` と同じく出してから戻る。
- どのジャンプがあるかは、AST を先読みせず、本体のコンパイルで `leave` が実際に出したもので決める（`Cx::exits`。一致しない所を作らない）。
- 外側は `DefineClass` / `SingletonClass` の後で、本体にあるジャンプの番号だけを `array_element` で読んで分岐し、そこに同じジャンプを書いたのと同じコードを出す（ループの `break` なら外側の `ensure` を出してから出口へ、ブロックなら `Break`、外側もクラス本体ならまた Array を返す）。
- だから、`ensure` の順・`$!`・cref・既定の可視性の後始末は、どれも「クラス本体が普通に終わる」道と「外側でふつうに `break` する」道のもの。フレームの巻き戻し（4 章の `unwind`）は通らない。`--jit` も同じで、新しい op は無い。
- 外へ出るジャンプの無いクラス本体のコードは変わらない（Array を作らない）。
- 本体の中の block の `return`（`class << self; [1].each { return 2 }; end`）は、この Array ではなく `NonlocalReturn`。クラス本体の frame を行き先にせず、その下の frame（クラスを開いた所）の home へ進む（`Vm::return_home`、CRuby の `vm_throw_start` と同じ）。だから、クラス本体の呼び出しが戻す値はいつもコンパイラの作った Array か、普通の値。クラスを通って最上位に着いたら LocalJumpError。`IS_HOME` と `home` は、既定の可視性と `$~` の持ち主なので変えていない。
  - 最初の版（7032ecb）はここを見落とし、block の `return` の値を Array と取り違えて panic した（review が見つけた。`return [7, nil, nil, nil, true]` は黙って 7 になった）。
- ループの条件の中のジャンプも、そのループのもの（`while (break if x; y)`。前は外側のループに効いていた）。
- 採らなかった案: `Jump`（例外の道）に「ループの出口」を足す。ループは今 `unwind` に出てこない（関数の中の分岐だけ）ので、ループごとに handler の表が要る。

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
- **レジスタの数**（jit-s0、2026-12-22）: `regs` は固定の容量になった（1.2）。`Vm::reserve(top)`（`SMALL_FRAME` = 16 を超えるフレームと、builtin の引数を置くところ全部）は `top` が `Ctx::reg_limit` を超えると SystemStackError にする。`reg_limit` は main の context で 16,777,216（アドレス空間 128 MiB）、Fiber の context で 2,097,152（16 MiB、機械スタックと同じ）。容量はそれに `MAX_FRAMES * SMALL_FRAME`（160,000）を足した数で、16 レジスタ以下のフレームは検査なしで積める余白（JIT のコードが検査なしで積む。docs/jit.md 3.2）。フレームではこの上限に届かない（10,000 段 × 1,677 レジスタ）。届くのは 1 回の呼び出しの引数: `f(*a)` は `a` の要素をレジスタに置くので、**上限より多い要素の splat は SystemStackError になった**（それまでは `regs` が伸びた。main で 3,000,000 個は通り 20,000,000 個は SystemStackError、Fiber の中では 3,000,000 個が SystemStackError: `tests/run.rs` の `fixed_register_stack`）。最初の版は上限を 1,000,000（10,000 段 × 100）にして rubyharness の `cruby_test_ruby_fixes_1017`（`splat_rest(*(1..3_000_000))`）を落とした（actual: SystemStackError、expected: 3000000）。
- **Rust の再帰**: 残るのは入れ子の `run`（builtin から Ruby、まれな op）だけ。入れ子の `run` に入る時にネイティブスタックの使用量を調べ（`run_main` の入口と今の局所変数のアドレスの差。参照を整数にするだけで `unsafe` は要らない）、上限を超えたら SystemStackError にする（Rust のスタックが溢れて SIGSEGV で落ちる道を塞ぐ）。
  - **入れ子の `run` 以外の再帰**（deepnest-1、2026-12-16）: 同じ下限（`Vm::native_floor`、上限を超えるアドレス）を、`eval` / `require` / `load` の parse とコンパイルにも使う。コンパイラは `Compiler::expr` の入口で見て `CompileError { too_deep }` を返し、呼び手が SystemStackError にする。prism の AST の読み込み（`Reader::node`、1 段約 0.5〜0.7 KB）は生成コードで失敗の道が無いので、先に `prism_generic::deeper_than` が再帰無しで深さを数え、残りのスタック / 1 KB を超えたら読まずに SystemStackError（node は 5 byte 以上なので、小さい buffer は数えない）。prism の C の再帰（`pm_serialize_node` 1 段約 80 B、`v + v` は 2 byte で 1 段）は止められないので、ソース 1 byte あたり 128 B が残りに収まらないときだけ、その大きさのスタックのスレッドで C を呼ぶ（`prism::call_within`）。builtin の `Array#flatten` / `join` / `hash`・`Hash#hash` の入れ子も `Vm::check_native_stack` で見る。main のスクリプト自身の parse とコンパイルは `run_main` の前なので見ない（256 MB）。
  - **訂正**: 設計の最初の版は「入れ子 1 段には少なくとも builtin と Ruby のフレームが 1 つずつ要るので、深さは `MAX_FRAMES / 2` で抑えられる」と書いていた。これは誤り。`slow_op` から入れ子にする道（補間の `to_s`、`method_missing`、演算子の再定義、クラス本体、`===`）は builtin のフレームを積まないので、1 段 1 フレームで `MAX_FRAMES` 段まで入れ子になる（下の表の `to_s` と `mm`）。
- **スレッドのスタック**: 1 GB を 256 MB に縮め、入れ子の `run` はその終わりの 32 MB 手前で SystemStackError にする（段 5、dbd3fb3）。main スレッドの大きさは `ulimit -s` で変わるので、スレッドは残した。Ruby から Ruby の再帰はネイティブスタックを使わないので、深さ 100,000 の再帰も 10,000 で SystemStackError になるだけで、Rust のスタックの大きさには関わらない。

入れ子の `run` の深さとネイティブスタック（2026-11-27、開発機、1 回ずつ。どの道も SystemStackError まで再帰し、最も深い入れ子の `run` の入口でのスタックの使用量。一時的な計測のコードで取り、commit していない）:

| 道（1 段で Rust に入る所） | garuby の段数 | release のバイト数（1 段あたり） | debug のバイト数 | CRuby master の段数 |
|---|---:|---:|---:|---:|
| メソッドだけ（Rust に入らない） | 9,999 | 1,129（入れ子なし） | 13,729 | 11,913 |
| `1.times { 再帰 }` | 3,333 | 4,052,985（1,216） | 45,329,281 | 3,971 |
| `[1].each { 再帰 }` | 3,333 | 4,052,985（1,216） | 45,329,281 | 4,095 |
| `{a: 1}.each { 再帰 }` | 3,333 | 4,692,921（1,408） | 46,395,841 | 4,095 |
| `C.new`（`initialize` の中で再帰） | 4,999 | 8,238,409（1,648） | 78,464,785 | 10,919 |
| `Proc#call` | 4,999 | 6,638,729（1,328） | 69,346,609 | 13,103 |
| 補間の `to_s` | 9,997 | 11,195,577（1,120） | 134,666,593 | 10,079 |
| `method_missing` | 9,997 | 14,075,833（1,408） | 148,435,937 | 10,919 |

- 一番深いのは debug の `method_missing` の 148 MB。256 MB − 32 MB = 224 MB の上限には届かない（debug でも release でも、どの道も先に `MAX_FRAMES` で止まる: 確かめた）。
- 検査が効くこと: 一時的にスタックを 16 MB、上限を 12 MB にした release で `method_missing` の道を走らせ、8,936 段で SystemStackError になり、落ちなかった（1 回）。
- 余白の 32 MB は、検査の後で builtin が Rust の中だけで使う分（入れ子の `run` を通らない Rust の再帰、例えば深く入れ子になった Array の `inspect`）のため。その再帰自体には検査が無い（todo に残す）。

## 7. GC

- root はいまと同じ: `regs[..sp]`、`blocks` の `self_v` / `env`、定数・グローバル・クラスの変数、`Vm::roots`、割り当て中のオブジェクト。`sp` は「一番上のフレームの終わり」（`reload!` が設定）か「builtin の引数の終わり」（`invoke` が設定）で、いまの規則と同じ意味。
- `CFrame` はヒープ値を持たない（1.1）ので、フレームの列は走査しない。フレームの `self` と引数はレジスタにある。
- docs/gc.md の決まり（割り当て・呼び出しをまたいでヒープ値を Rust の変数に持たない）は変わらない。むしろ、インタプリタが Rust の局所変数に持っていた `Frame` が無くなる（もともとヒープ値は無かった）。フレームの用意（引数の配置 → nil の fill → `*rest` の割り当て）の順もいまの `invoke` と同じ。
- `GARUBY_GC_STRESS=1` で、深い再帰・例外・`break`・`ensure`・builtin から block への入れ子を流して確かめる（各段の自前テスト）。
- docs/gc.md は、`run` が `sp` を上げ下げする書き方（「the frames (`run` sets `sp` ...)」）を、設計が確認された後に直す。

## 8. Fiber（saruby 式。8.1〜8.6 は設計、8.7 が実装の記録）

**決定（user 2026-11-27「1 でいきましょう」）**: saruby と同じく、Fiber ごとに**機械スタック**と **VM の列**（フレームの列・レジスタの列ほか）を持ち、切り替えでは両方を入れ替える。Rust の builtin がどこで VM を呼び直していても（`Integer#step` のブロックの中、`<=>`・`hash`・`to_s`・`initialize` のような callback の中でも）`Fiber.yield` できる。「Rust のフレームを挟まない」という仮定は置かない。

経緯（撤回した案も残す）: 設計の最初の版は (b)「ブロックを呼ぶ builtin を prelude（Ruby）で書き、切り替えは VM の列の入れ替えだけ」を第一案にしていた。user の指摘（「Rust の builtin が呼び返す Ruby（`<=>`・`hash`・`to_s` などの callback）は任意の Ruby が走るので、そこで `Fiber.yield` しないという仮定はナイーブ」）で取り下げた。`Integer#step` を prelude に移す件も不要になった。(a)（Fiber ごとに OS のスレッド）は比べた候補として下の表に残す。

Optcarrot（docs/optcarrot.md #19）: `PPU#run` が `Fiber.new { main_loop }` を `resume` し、`main_loop` は `341.step(589, 8) do … wait_two_clocks … end` の中（builtin `Integer#step` が呼んだブロックの中）から `Fiber.yield` する。CRuby master で `-f 60` を流すと `resume` 5,333 回・`Fiber.yield` 5,332 回（1 フレームに約 89 往復。この機械で 1 回、`Fiber#resume` と `Fiber.yield` を prepend で数えた）。

### 8.1 Fiber ごとに持つもの（control frame stack との関係）

| | 置き場所 | 切り替えで |
|---|---|---|
| 機械スタック（Rust のフレーム） | Fiber ごとに `mmap` した領域（下端にガードページ）。main は main のスレッドのスタック | `rsp` を入れ替える（asm の switch） |
| フレームの列 `frames` | Fiber ごとの `Vec<Frame>` | `Vm` の中の「いまの Fiber の文脈」と `std::mem::swap` |
| レジスタの列 `regs` と `sp` | Fiber ごとの `Vec<Value>` と整数 | 同じく swap |
| `blocks`（積んだブロック） | Fiber ごと（呼び出しの出入りで push / truncate するので、Fiber 間で混ぜられない） | 同じく swap |
| `roots`（builtin が呼び出しをまたいで持つ値） | Fiber ごと（`push_root` / `pop_root` は Rust のフレームの入れ子に沿った LIFO なので、別の機械スタックの builtin と混ぜると壊れる） | 同じく swap |
| 機械スタックの範囲（SystemStackError の検査に使う） | Fiber ごと | 同じく swap |
| `default_visibility`・`missing_reason`・`scratch` | 設計の時点では「当面は `Vm` に 1 つ、実装の段で決める」。決着は 8.7（`missing_reason` は Fiber ごと、ほかの 2 つは `Vm` のまま。`$!` と再帰の guard の表も Fiber ごと） | — |

- 切り替える文脈は `Vm` の中の 1 つの構造体（CRuby の `rb_execution_context_t`、saruby の `Ctx` にあたる。名前は実装の段で決める）にまとめ、`Vm` の中の「いまの文脈」と Fiber の表の項目を swap する。いまの `Vm::regs` / `frames` / `blocks` / `sp` / `roots` をこの構造体に移すのは Fiber の段の最初の機械的な変更（builtin は `vm.recv(&a)` などを通すだけで、これらを直接触っていない: grep で確認）。
- 各 Fiber のフレームの列の底は `ENTRY` のフレーム（Fiber の本体のブロック。Fiber の機械スタックの上の `fiber_main` が入れ子の `run` を始める）。
- **入れ子の `run`（3.1）と機械スタック**: 入れ子の `run` 1 段は、いま走っている Fiber の機械スタックの上にできる。`ENTRY` のフレームは「この下の Rust のフレームは、この Fiber の機械スタックにある」の印になる。Fiber の中の Ruby から Ruby の呼び出しは cfs に積むだけで機械スタックを使わないので、Fiber の機械スタックは入れ子の `run` の段数ぶんだけあればよい（saruby は木を歩く評価器で Ruby の 1 呼び出しが Rust の再帰なので 16 MiB を取っている。garuby はそれより小さくできる見込み。大きさは入れ子 1 段のバイト数を測って決める）。

### 8.2 saruby から持ち込むもの・持ち込まないもの

持ち込む（`~/ruby/astrust/sample/saruby/src/fiber_os.rs`、`fiber.rs`、`docs/unsafe_catalog.md` の「Fiber: stacks and context switch」）:
- 機械スタックの切り替え: naked asm の `switch_stack`（callee-saved の 6 つを push、`rsp` を保存・入れ替え、pop、2 語を受け渡し）、最初の切り替え用の `fiber_start` / `trampoline`、`switch` の薄い包み。saruby の測定で resume + yield の往復 403 cycles（`2026-11-21-saruby-fiber`）。
- 機械スタックの確保: `mmap`（NORESERVE）+ ガードページの `mprotect`、解放時の `madvise(DONTNEED)` と小さな使い回しの pool、`munmap`。
- Fiber の意味論（resume / yield / 二重 resume の FiberError / 終わった Fiber への resume / 例外の受け渡し）の作り方と、saruby で見つかった不具合の記録（`a` が `b` を resume し `b` が `a` を resume するとスタックが壊れた: unsafe_catalog の 38 番）をテストに取り込む。
- `unsafe` を 1 つのモジュール（garuby では例えば `fiber_os.rs`）に閉じ込め、ほかは `#![deny(unsafe_code)]`、1 つずつ `docs/unsafe.md` に記録する形（CLAUDE.md「安全性の指標」）。

持ち込まない:
- **中断中の機械スタックを ambiguous（保守的）に走査すること**（saruby の `visit_stack` / `stack_words`、`unsafe` 1）。garuby は precise moving GC で、決まり（docs/gc.md: 割り当て・呼び出しをまたいでヒープ値を Rust の変数に持たない）がある。Fiber の切り替えは必ず呼び出し（`Fiber.yield` / `resume`）の中で起こるので、中断中の Rust のフレームが切り替えの後に使うヒープ値は、レジスタの列か `roots` から読み直したものだけになる。だから中断中の機械スタックは root にしない（8.3）。
- **nil を読むファイルを `mmap` した値スタック**（saruby の `nil_slots`、`unsafe` 6）。garuby のレジスタの列は Fiber ごとの `Vec<Value>` のままにする（safe）。Fiber を大量に作った時のメモリが問題になったら、そのとき測って考える。
- `Token::mint` の型による文脈の管理（saruby の `Ctx` 固有）。garuby では、Fiber の機械スタックの上の最初のフレームが `&mut Vm` を得る 1 箇所の `unsafe` が代わりになる（8.4）。

### 8.3 GC との関係（precise moving GC）

- **root**: いま走っている文脈の `regs[..sp]` / `blocks` / `roots` に加えて、中断中の各 Fiber の文脈の `regs[..sp]` / `blocks` / `roots`（Fiber の表から）。`frames` はヒープ値を持たない（1.1）ので、どの Fiber のものも走査しない。
- **中断中の機械スタックにヒープ値は残るか**: 残りうる（Rust の局所変数に、切り替えの前に読んだ `Value` のビットが残る）。ただし決まりにより、切り替え（呼び出し）の後にそのビットを使う Rust のコードは無い（使えば、いまでも `vm.send` をまたいだ時と同じ rooting の誤り）。だから root にはせず、動いた後の古い参照は使われないまま捨てられる。この前提は Fiber が入る前からの決まりそのもので、新しい前提ではない。
- 確かめ方: debug ビルド（と `gc_check`）では、古い参照を `Heap::get` すると panic する（GC 回数の検査）。`GARUBY_GC_STRESS=1` で、builtin のブロックの中から `Fiber.yield` し、別の Fiber で割り当てて GC を起こし、戻って builtin が続きを走るテスト（`Integer#step`・`Array#each`・`Hash#each`・`sort` の `<=>` の中など）を流せば、決まりの破れは panic で見つかる。ただし通った経路だけ（docs/todo.md「builtin の rooting は目で確かめている」と同じ限界）。
- 回収: Fiber のオブジェクトが Fiber の表の添字を持つ（オブジェクトは動いても添字は変わらない）。何からも参照されない中断中の Fiber は、CRuby と同じく `ensure` を走らせずに捨てる。そのとき機械スタックの上の Rust のフレームは drop されないので、それらが持っていた Rust のヒープ（`Vec` など）は漏れる（未定義動作ではない）。表の項目を GC と連動させて消すかは Fiber の段で決める（最初は終了まで残す案）。→ fiber-gc-1（2026-12-16）で入れた: Fiber object が届かない Fiber の文脈と機械スタックを GC が捨て、添字を使い回す（docs/gc.md「Fibers」）。

### 8.4 `unsafe` の見込み

saruby の Fiber 関係は 23（fiber_os.rs 22、fiber.rs 1）。garuby の見込みは **10 前後**（未確定。実装の段で 1 つずつ `docs/unsafe.md` に書く）:

| 何 | 数 | saruby との違い |
|---|---:|---|
| `switch_stack` / `fiber_start`（naked asm）と `switch` の呼び出し | 4〜5 | 同じ |
| 機械スタックの `mmap` / `mprotect` / `madvise` / `munmap` | 4 | 同じ |
| 新しいスタックに最初のフレームを書く | 1 | 同じ |
| Fiber の機械スタックの上で `&mut Vm` を得る（trampoline） | 1 | saruby は Fiber ごとの `Ctx` の `Box` と `Token`。garuby は `Vm` が 1 つなので、中断している側の `&mut Vm` と同じものへのもう 1 つの `&mut` になる。「文脈は 1 度に 1 つしか走らない」が安全の条件（saruby の H2 と同じ形） |
| 中断中のスタックの ambiguous な走査 | 0 | 持ち込まない（8.3） |
| nil の値スタック | 0 | 持ち込まない（8.2） |

`unsafe` は Fiber の機械側のモジュールだけ。`vm.rs`・`builtins` などは `#![deny(unsafe_code)]`。

実装の結果（fiber-1）: `fiber_os.rs` に操作 10（キーワード 11）。内訳は docs/unsafe.md。上の表との違い: libc の宣言の `unsafe extern` が 1 つ増え、`switch` の包みは safe な関数にした（`fiber.rs` に `unsafe` を置かないため。代わりに使い方を実行時に検査する: docs/unsafe.md 2.1）。

### 8.5 比べた候補（記録）

| | saruby 式（決定） | (a) Fiber ごとに OS のスレッド | (b) VM の列だけ入れ替え（block を呼ぶ builtin を prelude に） |
|---|---|---|---|
| Rust のフレームを挟んだ `Fiber.yield` | できる | できる | できない（FiberError）。callback（`<=>` など）の中を考えると仮定が弱い（取り下げた理由） |
| `unsafe` | 10 前後（8.4） | 増えない | 増えない |
| 切り替えの費用 | saruby で往復 403 cycles | futex の受け渡し（µs の桁と見込む、未計測） | `Vec` の swap と `reload!`（数十命令、未計測） |
| GC | 8.3 | 中断中のスレッドのスタックは root にしない（同じ決まり） | Rust のスタックは関わらない |
| ほかの代償 | 機械スタックの確保と回収 | `Vm` を `Send` に、スレッドの片付け | block を呼ぶ builtin を Ruby で書き直す |

### 8.6 この段（control frame stack）で保ったもの

lead の指示（2026-11-27）どおり、Fiber の作りが決まる前から、次の 2 つを壊さない形にした:
1. フレームの列とレジスタの列を Fiber ごとに持てる形: `frames` / `regs` / `blocks` / `sp` / `roots` は `Vm` のフィールドで、インタプリタと builtin はそれらを `Vm` を通してだけ使う（静的な場所や Rust の局所変数に、フレームの列の中を指す参照を持たない）。`run` は毎回 `frames.last()` から読み直す（`reload!`）ので、`frames` を入れ替えれば別の Fiber の続きを走る。
2. 入れ子の `run` の境目（`ENTRY`）を、機械スタックを分ける単位にできる形: Rust から Ruby に入る所は `invoke` / `invoke_block`（`enter_func` / `enter_block` に `ENTRY` を付けて `run`）の 2 つに集めた。Fiber の本体も、Fiber の機械スタックの上でこの道を通って始まる。

### 8.7 実装（fiber-1、2026-11-27）

コード: `vm.rs` の `Ctx` と `Vm::ec`、`fiber.rs`（意味論、safe）、`fiber_os.rs`（機械スタックと切り替え、`unsafe` はここだけ: docs/unsafe.md）。

**文脈（`Ctx`）**: `regs`・`sp`・`blocks`・`frames`・`roots`・`native_base` / `native_limit`・`missing_reason`・`errinfo`（`$!`）・`walking` / `hash_recursed`（再帰した構造の guard）。走っている文脈は `Vm::ec`（`Vm` に埋め込んだ構造体で、`Box` ではない。`self.ec.regs` は `self.regs` と同じく `Vm` からの固定のオフセットなので、間接は増えない: 命令数は下の表）。走っていない Fiber の文脈は Fiber の表（`Vm::fibers`、添字 0 が root = スレッド自身のスタック）にあり、切り替えは `Vm::ec` と表の項目の `std::mem::replace` と、`fiber_os::switch`（機械スタック）。

**Fiber ごとにしたもの・しなかったもの**（8.1 の表の最後の行の決着）:

| 状態 | 置き場所 | 理由 |
|---|---|---|
| 再帰の guard のたどり中の表（rec-1 の thread-local `WALKING` と `HASH_RECURSED`） | `Ctx`（Fiber ごと） | 表は「いま `inspect` / `==` / `hash` / `join` の途中にいる Rust のフレーム」の列で、そのフレームは Fiber の機械スタックにある。共有だと、ある Fiber が `inspect` の途中で中断している Array を別の Fiber が `inspect` した時に再帰と誤認し（`[...]`）、pop の順も崩れる。`tests/rb/fiber_state.rb` が、移す前は落ちることを確かめた |
| `missing_reason` | `Ctx`（Fiber ごと） | 「`method_missing` を呼んだ理由」を、ユーザの `method_missing` が `super` するまで覚えておく値。その間に任意の Ruby が走る（切り替わりうる）。CRuby も ec に持つ |
| `$!`（`errinfo`） | `Ctx`（Fiber ごと）。`Vm::globals` から外した | CRuby は ec に持つ（Fiber ごと）。共有だと、`rescue` の途中で中断した Fiber の `$!` が resume した側に見え、引数なしの `raise` が別の Fiber の例外を投げ直す。`GetGlobal` / `SetGlobal` が名前を比べて `Ctx` を読む（ハッシュ表を引かなくなった） |
| `default_visibility`（引数なしの `private` など） | `Vm` に 1 つのまま。項目に「積んだ Fiber」を足した | 値は「フレーム（home の serial）ごとの既定の可視性」で、CRuby では cref が持つ（Fiber ごとではない）。クラス本体の中で作った Fiber のブロックが `def` すると、クラス本体の `private` が効く（CRuby master で確かめた。Fiber ごとにすると効かなくなる）。直したのはクラス本体の終わりの後始末だけ: 「入った時の長さまで切り詰める」だと、別の Fiber で中断しているクラス本体の項目を消してしまうので、「このクラス本体が始まった後の serial で、この Fiber が積んだ項目」だけを消す |
| `scratch`（`yield` の引数の作業用 `Vec`） | `Vm` に 1 つのまま | `take` して使い、終わったら戻す形なので、途中で別の Fiber（や入れ子の `yield`）が使っても壊れない（その間は空の `Vec` を新しく確保するだけ） |
| `frame_serial`・inline cache・`redefined`・メソッド表・ヒープ | `Vm` に 1 つ | 全 Fiber で共有するもの |

**Fiber の状態と規則**は CRuby の `cont.c` と同じ（`prev` / `resuming` / `yielding`、エラーの文言と判定の順）。入れたのは `Fiber.new`・`#resume`・`Fiber.yield`・`#alive?`・`#transfer`・`#raise`・`Fiber.current`。入れていない: `#kill`、`Fiber[]` / `#storage`、`blocking:`、scheduler、`#inspect` の CRuby の形、Enumerator（外部イテレータ）。

**値の受け渡し**: `resume` / `yield` / `transfer` の引数とブロックの値は `Vm::fibers` の `xfer`（root）、投げる例外は `xfer_err` に置いてから切り替える（機械のレジスタでは渡さない）。Fiber の中で捕まえなかった例外は、そのまま（Fiber の中の backtrace のまま）`resume` した側の `Err` になる。ブロックの `break` と、メソッドの外へ出る `return` は LocalJumpError（CRuby と同じ）。

**機械スタック**: 最初の `resume` で確保し、終わった次の切り替えの直後に（自分のスタックの上では返せないので、次に走る側が）pool に戻す。大きさは 16 MiB（`MAP_NORESERVE`、触れたページだけ実メモリ）+ ガード 1 ページ。入れ子の `run` は終わりの 1 MiB 手前で SystemStackError（main は 256 MB の 32 MiB 手前: 6 章）。Fiber の中の Ruby から Ruby の呼び出しは機械スタックを使わないので、release では多くの道で先に `MAX_FRAMES`（Fiber ごとに 10,000）に当たる。debug は入れ子 1 段が約 15 KB なので約 1,000 段で機械スタックの検査に当たる。

**GC**: 設計（8.3）のとおり。root は走っている文脈に加えて、表の各文脈の `regs[..sp]`・`blocks`・`roots`・`errinfo` と、終わっていない Fiber の「Fiber のオブジェクト」と「ブロック（Proc）」、受け渡し中の値。中断中の機械スタックは見ない。**止める条件（中断中の機械スタックを root にしないと正しくならない経路）には当たらなかった**: `tests/rb/fiber_builtin.rb`（`Integer#step` / `times` / `upto`、`Array#each` / `map` / `sort`（ブロックと `<=>`）/ `index` / `include?` / `==` / `join` / `inspect`、`Hash` の `hash` / `eql?` / `each` / `inspect`、補間の `to_s`、`initialize`、`method_missing`、`Proc#call`、prelude の Enumerable の中から `Fiber.yield` し、resume した側が割り当てる）が `GARUBY_GC_STRESS=1` の debug ビルド（古い参照の検査つき）で 19,156 回の GC を通る。検査が効いていることは、表の文脈を root から外すと同じテストが「a stale reference」で落ちることで確かめた。

**回収していないもの**: 終わっていない Fiber は、どこからも参照されなくなっても回収しない（表が Fiber のオブジェクトを root にしている）。その機械スタック（仮想 16 MiB、実メモリは触れた分）と文脈は `run_main` の終わりまで残る。終わった Fiber は機械スタックと文脈を返し、表の項目だけが残る（添字を使い回していない。下の表の RSS からの見積もりで 1 本あたり約 360 バイト）。回収するには「Fiber のオブジェクトが生きている時だけ、その文脈を root として走査する」ephemeron 風の繰り返しが collector に要る（todo）。

測ったもの（開発機、release、2026-11-27。時間は負荷のある開発機なので命令数を主に）:

| | 値 |
|---|---|
| resume + `Fiber.yield` の 1 往復（`f.resume` を 100 万回のループから、同じループで `f.alive?` を呼ぶものを引いた差。各 3 回） | garuby 1,485 命令・約 550〜565 cycles、CRuby master 1,028 命令・約 285〜305 cycles |
| うち Fiber のコード（`perf record` の `fiber_*`・builtin の閉包・`switch_stack` の割合 28.4 %、1 回） | 約 570 命令（切り替え 2 回分）。残りは Fiber の中のループと、定数 `Fiber` の検索（inline cache が無く、毎回 `ancestors` の `Vec` を作る: 約 170 命令、往復の約 11 %。最初に約 270 と書いたのを agent の報告で訂正、2026-11-27）、builtin の呼び出し 2 回 |
| 中断中の Fiber を 10,000 / 30,000 本持つ（1 回ずつ） | 最大 RSS 139 MB / 404 MB（1 本あたり約 13 KB: レジスタの列 8 KB と機械スタックの触れたページ）。CRuby master は 10,000 本で 145 MB |
| 終わった Fiber を 100,000 本（1 回） | 最大 RSS 41 MB（表の項目が残る分） |

命令数（instructions:u、開発機、各 3 回の最小〜最大。fiber-1 の前は 1b17650）:

| bench | 1b17650 | 段 1: `Ctx` にまとめる（919138b） | 段 3: Fiber（13ee842） | 段 4: Fiber ごとの状態（86e734d） |
|---|---:|---:|---:|---:|
| fib | 15,216,944,165〜946,286 | 15,216,942,539〜956,581 | 15,216,956,328〜961,999 | 15,194,429,517〜433,061（−0.15 %） |
| while | 12,862,999,596〜3,005,034 | 12,863,002,137〜010,739 | 12,863,015,363〜018,410 | 12,862,997,115〜3,000,222 |
| tak | 29,977,343,068〜345,458 | 29,977,342,494〜358,888 | 29,977,359,468〜360,208 | 29,931,540,714〜543,749（−0.15 %） |
| gcd | 27,944,280,288〜283,762 | 27,944,279,010〜28,040,284,513 | 27,944,294,311〜299,480 | 27,939,131,559〜138,732 |

（段 1 は同じ命令数。段 3 の +1.4 万は起動時のクラスと builtin の登録。段 4 の減りは `slow_op` の `GetGlobal` / `SetGlobal` に腕が増えたことによるコード配置の変化と見ているが、内訳は調べていない。段 1 の gcd の最大値 1 回だけ +0.34 % の外れ値があった（同じバイナリの残り 2 回は基準と同じ。原因は調べていない）。）

往復の費用を測ったプログラム（scratch に置いて流した。`perf stat -e instructions:u,cycles:u`）:

```ruby
# sw_switch.rb: 1,000,000 round trips (resume + Fiber.yield)
f = Fiber.new { while true; Fiber.yield; end }
i = 0
while i < 1_000_000
  f.resume        # sw_none.rb: この行だけ f.alive? にしたもの
  i += 1
end
```

rubyharness（`make test`、86e734d の release、1 回。基準は同じ手順を 1b17650 のバイナリで 1 回）:

| | PASS | FAIL | CRASH | WCRASH | TIMEOUT | REFTO |
|---|---:|---:|---:|---:|---:|---:|
| 1b17650 | 2,552 | 80,553 | 0 | 1 | 0 | 3 |
| fiber-1（86e734d） | 2,611 | 80,494 | 0 | 1 | 0 | 3 |

- PASS +59。harness は PASS した行の一覧を出さないので、別に t/hand と t/syntax の 2,267 ファイル（`tools/known-hangs.list` を除く）を両方のバイナリで流して stdout と終了コードを比べた: 違ったのは 8 ファイルで、すべて Fiber を使うもの（`builtin_subclass_proc_fiber`・`errinfo_restore_1122b`・`fiber_resume_multi_values`・`fiber_resume_transferring_1124`・`fiber_semantics_1121`・`fiber_stack_reuse_1120`・`fiber_switch_fpctl_1120`・`fiber_transfer_chain`）。t/cov は比べていない。
- `tools/why.rb`（最初のエラーの集計、2,270 ファイル）: `ok` が 198 → 200。変わったのは「uninitialized constant Fiber」だった 9 ファイルだけ（次の理由に進んだ: `GC`・`Thread`・`Fiber#blocking?`・`Fiber.scheduler`・ブロックなしの `times` の Enumerator など）。
- WCRASH の 1 つ（`range_huge_fixnum_walk_1125.rb`）は基準でも同じ（巨大な Range を 1 要素ずつ歩く。Fiber と関係しない）。
- Fiber に触れる 64 ファイルを先に 1 つずつ流して、TIMEOUT と signal での終了が無いことを確かめた（PASS 6、残りは Regexp・Thread・`GC`・Enumerator など別の理由で DIFF）。

Optcarrot（docs/optcarrot.md の #19）: 付録 A のまとめファイルに、Fiber の避け方を**入れずに**（`PPU#run` の `Fiber.new { main_loop }`・`resume`・`Fiber.yield` は元のまま）、ほかの避け方のうち #2・#4（Regexp）、#3（定数への多重代入）、#7（オプションを Hash で渡す）、#9（`method` の shim）、#18（ブロックなしの `step` だけ Array を返す shim。ブロックつきは builtin を呼ぶ）を入れて（#7 がまだ要るかは確かめていない。ほかの 5 つは、入れる前の garuby のエラーを見て足した。#1・#5・#6・#8・#10〜#17・#20 は入れずに動いた。うち #6 の `split` はコマンドラインの解析の中で、#7 のために通っていない）、garuby（release）の `-f 180` が `checksum: 59662`（CRuby master と同じ）。debug ビルドで `GARUBY_GC_STRESS=2000`（2,000 回の割り当てごとに GC、422 回）の `-f 40` も CRuby と同じ `checksum: 60838`。`341.step(589, 8) do … end` は builtin の `Integer#step` のままで、その中のブロックから `Fiber.yield` している。

入れた shim（1 行目に `; ` でつないで差し込む。#3・#4 の書き換えは docs/optcarrot.md の表のとおり、#2 は 3 つのクラス / モジュールの本体を空行にして `OPTIONS = []` を残す）:

```ruby
class Object; def method(name); o = self; lambda { |*a| o.__send__(name, *a) }; end; end
class Integer; alias __step step; def step(lim, st = 1, &b); return __step(lim, st, &b) if b; res = []; i = self; while i <= lim; res << i; i += st; end; res; end; end
```
## 9. deopt

`CFrame` は `(func, pc, base)` とレジスタの組で、JIT のコードが side exit で interpreter のフレームを作り直す（design.md 9 の `DeoptPoint { resume_pc, live_values, frames }`）時は、レジスタに値を書いて `CFrame` を積み、`run` に入るだけになる。インライン化したメソッドのフレームを作り直すのは、複数の `CFrame` を積むこと。

## 10. 性能の予算

- fib / tak（Ruby から Ruby の呼び出しが大半）の命令数を、いまより増やさないのが目標。見積もりは 2.2 の −3 %〜+1.5 %。
- **止める条件**: どの段でも fib か tak が +2 %（基準の最大値から）を超え、その段の中で戻せない時は、実装を止めて報告する。
- while（呼び出しなし）は `run` の大きさの変化だけを見る（`Op::Return` の分岐が増える分）。+1 % を超えたら同じく止める。
- gcd は呼び出しと while の両方。
- builtin のフレーム（3.2）は、fib / tak / while / gcd では呼ばれない。builtin の多い rubyharness のベンチ（`array_access.rb`・`aryidx.rb`・`block.rb`）の命令数を段の前後で並べて出す（3.2 の表）。

結果（instructions:u、開発機、各 3 回の最小〜最大。基準は 0 章の 2211488）:

| bench | 2211488 | 段 1（16f8ed4） | 段 2+3（31a1a59） | 段 4（ec78f19） |
|---|---:|---:|---:|---:|
| fib | 15,777,872,302〜878,498 | 15,912,913,173〜916,363（+0.9 %） | 15,282,708,631〜713,170（−3.1 %） | 15,192,679,232〜684,654（−3.7 %） |
| while | 13,761,242,376〜248,522 | 14,211,243,054〜247,689（+3.3 %） | 12,861,244,570〜248,726（−6.5 %） | 12,861,245,426〜250,586（−6.5 %） |
| tak | 30,868,682,697〜687,953 | 31,040,429,044〜434,428（+0.6 %） | 30,112,980,204〜981,353（−2.4 %） | 29,929,785,622〜790,080（−3.0 %） |
| gcd | 28,656,490,135〜496,660 | 28,917,058,561〜063,667（+0.9 %） | 28,023,943,365〜947,471（−2.2 %） | 27,895,381,697〜386,982（−2.7 %） |

（% は最小どうしの比。段 1 は途中の形で、while の +3.3 % は `run_body` の `ops` がスタックに落ちたため（逆アセンブルで、dispatch のたびに `ops` を `0x30(%rsp)` から読み直していた）。段 2 で `run` の形を変えて戻った。段 2 を最初に書いた形では fib +2.3 %・tak +3.0 % だった。callgrind で数えると、`enter_func` が `slow_op` から別の関数として呼ばれ、prologue / epilogue と引数の受け渡しに 1 呼び出し約 20 命令かかっていた。`#[inline(always)]` にして上の値になった。段 5（dbd3fb3）は段 4 と同じ値: fib 15,192,680,248〜685,811、while 12,861,246,656〜251,992、tak 29,929,787,785〜793,270、gcd 27,895,380,273〜388,485。）

- 段 2+3 の差の内訳は見ていない（2.2 の見積もりは表の形で確かめていない）。時間は測っていない（開発機では命令数だけ）。

## 11. 兄弟の実装・YARV との比較

- **YARV**（`vm_core.h` の `rb_control_frame_t`）: `pc`・`sp`・`iseq`・`self`・`ep`・`block_code`・`jit_return` の 7 語（56 バイト）。VM stack の 1 本の領域に、値は下から、control frame は上から積む。cfunc もフレームを積む。`VM_FRAME_FLAG_FINISH` のフレームが戻ると `vm_exec` を抜ける（この設計の `ENTRY`）。例外は `throw` 命令と catch table、C のフレームを越えるのは `EC_JUMP_TAG`（setjmp / longjmp）。garuby では longjmp の代わりに `Result` の `Err` が Rust のフレームを戻る。
  - garuby との違い: `self` はレジスタ（`regs[base]`）、`ep` はレジスタの outer env、`block_code` は `blk`（`blocks` の添字）。`sp` はフレームごとに持たない（レジスタの数は関数ごとに決まっていて、`top` は `base + nregs + nenv` で出る）。
- **ASTrust（saruby）**・**ASTro（koruby）**: どちらも AST の評価が Rust / C の再帰で、`Frame` / `Block` はマシンスタックに置く（ASTrust の docs/gc.md「`Block` and `Frame` structs live on the machine stack」）。Fiber は saruby がマシンスタックの切り替え（`fiber_os.rs`、`unsafe` を含む行が 23）で持つ。garuby は兄弟と違い、VM の持つフレームの列にする（design.md 11.2「VM continuation」の側）。Fiber は saruby と同じくマシンスタックを切り替える（8 章。`unsafe` の決まりは 2026-11-27 に「最小限」に変わった: CLAUDE.md「安全性の指標」）。

## 12. 実装の段

済み: 段 1（16f8ed4）、段 2 と 3（31a1a59、1 つの commit）、段 4（ec78f19）、段 5（dbd3fb3）。段 4 の後で 3.2 の費用を報告して止め、user の回答（2026-11-27「今のままでよくて、TODO にいれときましょう」）で、builtin のフレームは 48 バイト・1 回 25 命令のまま段 5 に進んだ。

各段で commit し、`cargo build --release` / `cargo test --workspace`（警告 0）、関係する自前テスト（通常と `GARUBY_GC_STRESS=1`）、命令数（fib / while / tak / gcd、各 3 回）、深い再帰（10,000 / 100,000、深い再帰の中の例外・`break`・`ensure`）を CRuby master と比べる。

1. **フレームの列を入れる（再帰はまだ残す）**: `CFrame` を `run` の出入りで push / pop し、`Frame` の値渡し・`homes`・`depth` を `frames` に置き換える。挙動は変えない。命令数の変化を見る（`homes` と値渡しが消える分）。
2. **Ruby から Ruby の send / super を再帰なしに**: `Op::Send` / `Op::Super` の `Method::Func` で積んで `Ok(true)`、`Op::Return` で降ろす。`unwind` を cfs の上のループにする。入れ子の `run` は `ENTRY` で。
3. **`yield` を再帰なしに**: `Op::InvokeBlock`（`&:sym` 以外、lambda を含む）。
4. **builtin のフレームと raise の時点の backtrace**: 3.2 と 5 章。`caller_home` を `frames` から。
5. **深さ**: `MAX_FRAMES` とネイティブスタックの検査、スレッドのスタックを縮める。

## 13. 決めたこと（lead / user、2026-11-27）

決めたこと:
1. Fiber: saruby 式（8 章）。最初の版で問うた (a) / (b) は 8.5 に記録として残す。
2. builtin の呼び出しでもフレームを積む: 「提案どおりでよい」。ただし実測が見積もりを超えた（3.2）ので、下の 6 で決め直してほしい。
3. `MAX_FRAMES` は 10,000、builtin のフレームも数える: 「提案どおりでよい」。
4. 止める線は fib / tak +2 %・while +1 %: 「提案どおりでよい」。
5. `Integer#step` を prelude に移す件: Fiber が saruby 式になって不要。

6. builtin のフレームの費用（1 回 23〜25 命令。`array_access.rb` +4 % など、3.2 の表）と `Frame` の大きさ（48 / 56 バイト）: user（2026-11-27）「今のままでよくて、TODO にいれときましょう」。48 バイト・builtin のフレームを積む形のまま。軽いフレームと「入れ子に入る時だけ名前を残す」案は lead が todo に入れる。

## 14. 確かめたこと / 確かめていないこと

確かめた:
- 基準の命令数（0 章の表。この worktree の 2211488 を release でビルドして各 3 回）。fib の `perf record` の関数ごとの割合（1 回）。
- CRuby master の SystemStackError までの段数（11,913 / 3,971 / 4,095、1 回ずつ）、`f(10000)` が通り `f(100000)` が `stack level too deep` になること。
- CRuby master の backtrace: 投げ直した例外は最初の backtrace のまま、`Array#each` / `Integer#times` / `Kernel#then` の段は呼び出し元の行と名前で出る。
- Optcarrot の Fiber の往復の回数（CRuby master、`-f 60` で `resume` 5,333 回、1 回）。
- builtin（`builtins.rs`・`array.rs`・`hash.rs`・`proc.rs`）が `vm.regs` / `vm.sp` を直接触らないこと（`grep`）。`unsafe` は `grep -rn unsafe crates/*/src` で 5。

- 段 5: 入れ子の `run` のネイティブスタックの使用量と段数（6 章の表）、検査が SIGSEGV の代わりに SystemStackError にすること（小さいスタックで 1 回）、捕まえない SystemStackError の表示が CRuby と同じ形（段数だけ違う）。
- 実装の段 1〜4（12 章）: 各段の命令数（10 章の表）、builtin のフレームの費用（3.2 の表）、`cargo test --workspace` が通ること（debug。`tests/rb` を通常・`GARUBY_GC_STRESS=1`・小さいヒープの 3 通り）、新しい `tests/rb/frames.rb`（深い再帰・例外・`ensure`・`break`・`return`・builtin を挟んだ入れ子）と `tests/error/raised_elsewhere.rb`（別のフレームで投げ直した例外の backtrace）が CRuby master と一致すること。
- 2211488 では `raised_elsewhere.rb` の backtrace が CRuby と違っていた（投げ直したフレームを出していた）。段 4 で CRuby と同じになった。
- Fiber の節（8 章）のために、saruby の `fiber_os.rs`・`fiber.rs`・`docs/unsafe_catalog.md` の Fiber の行を読んだ（コードは書いていない）。

確かめていない:
- 2.2 の見積もりの内訳（合計の命令数だけ測った）。時間（sp4 では測っていない）。
- （fiber-1 で確かめた: 8.7。）8 章の Fiber の見込みのうち残るもの: 切り替えの時間（sp4 では測っていない。開発機の命令数と cycles だけ）、中断中の機械スタックを root にしない前提は「通った経路だけ」の確認であること（8.3）、何からも参照されない中断中の Fiber の回収（していない）。
- いまの garuby が prelude のメソッドの段を backtrace にどう出しているか（CRuby の `<internal:...>` と比べていない）。
- `make test`（rubyharness の全体）。全部の段が終わってから 1 回だけ回す決まりで、まだ回していない。
