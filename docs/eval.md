# 文字列の `eval` と Binding（設計）

eval-1（2026-12-06 JST）。基準は `72595bb`。**その後に実装済み**（文字列の `eval`、`Binding#eval`、`instance_eval` / `class_eval` の文字列）。この文書は実装の前に書いた設計で、「変えていない」「これから」はその時点のもの。
照合先は CRuby master（`~/ruby/install/master/bin/ruby`、2026-12-06 にこの機械で実行した結果を 4 章に書いた）。

## 0. 要約（推奨）

- **局所変数の置き場は、いまの `binding` と同じく「呼び出し位置の名前で印を付けた関数だけ、局所変数を全部環境（`Body::Env`）に置く」**。印の条件を `eval` / `instance_eval` / `class_eval` / `module_eval`（引数あり、受け手は問わない）と受け手なしの `binding` に広げる。saruby も同じ作り（`compile.rs` の `mark_all_captured`）。印の無い関数のコードは 1 命令も変わらない。
- **名前の表は静的なメタデータにする**: コンパイラが関数ごと（prelude を除く）に「親の関数・局所変数の名前と置き場（環境の何番目か／レジスタか）・環境の入ったレジスタ」を side table（`sigs` と同じ形）に残す。`binding` / `eval` は呼び出し元のフレーム（`ec.frames` の builtin でない一番上）の `func` と `base` からそれを引く。いまの `binding` の間に合わせ（呼ぶ直前に隠しのグローバル `$#binding_env` / `$#binding_names` に置く）は消す。これで `send(:binding)`・`Kernel.binding`・`Proc#binding` も同じ道で作れる。
- **印の無い関数に別の道（`send(:eval)`・`alias`・`method(:eval).call`）で来た `eval` は、文字列が「レジスタに置かれた局所変数」を読み書きするときだけ `NotImplementedError` にする**（変数名を出す）。それ以外（環境にある変数、自分の新しい変数、メソッド呼び出しだけのコード）は正しく走る。黙って見えないことにはしない（saruby はそう。間違った結果になる）。
- eval のコードは、Binding の名前の層を prism の `scopes` に渡して parse し、外の層をコンパイラの `envs` に前もって入れてコンパイルする。eval の最上位は「ブロック」として、呼び出し元の self・cref・メソッド・`home`・ブロックを持つ `BlockRef` を積んで走らせる（`yield_under` と同じ道）。**BASSAN の命令は足さない・変えない**。`unsafe` は要らない。
- eval の中の新しい局所変数は、builtin が走らせる前に作る新しい環境（親 = Binding の環境）に置く。Binding オブジェクトに対する eval なら、その後 Binding がこの環境と名前の層を持つ（CRuby と同じく、同じ Binding の次の eval から見える。暗黙の Binding の eval では消える）。
- 最初の実装の段は **E1: メタデータと印の拡張、`binding` の作り直し**（`eval` の本体はまだ）。そのあと E2（eval の核と `Kernel#eval`）、E3（文字列の `module_eval` / `class_eval` / `instance_eval`、fileutils の 118 本）と進める（8 章）。
- eval しない関数への影響: 実行時 0（呼び出しの経路・フレーム・`FuncInfo` に触らない）。コンパイル時は、名前を持つファイルだけ本体を 1 回余計に走査する（いまの `binding` と同じ）。fib / tak / loop / gcd は名前を持たないので `--dump-code` が同じになることと命令数で、各段で確かめる（5 章）。

## 1. 範囲と順序

### 1.1 数え方

- `cargo build --release`（この worktree、`72595bb`）の garuby で `tools/why.rb` を流した（`JOBS=2`、2026-12-06 JST、rubyharness の t/hand と t/syntax の 2814 本、1 本 15 秒）。各ファイルの stderr の最初のエラー行を数える（why.rb の正規化のまま）。ok 817。
- その最初のエラー行を正規表現で分類した（scratchpad の `count.rb`。分類は下の表の左の列）。**最初の止まりだけ**を数えているので、eval を入れたあと次の止まりで止まるファイルがある。抜けた数は各段のあとに同じ手順で数え直す。
- 参考に、ソースにその形を含むファイルの数（上限、grep）も出した。

### 1.2 結果

| 最初のエラー行 | 本数 | 段 |
|---|---:|---|
| 文字列の `module_eval` / `class_eval` / `instance_eval`（`eval of a String is not implemented`） | 161（うち fileutils.rb:2666 の `module_eval` 118） | E3 |
| `Kernel#eval`（`undefined method eval`、Binding のものを含む） | 51 | E2 |
| `TOPLEVEL_BINDING` | 5 | E4 |
| Binding のほかのメソッド（`implicit_parameters`・`irb`・`source_location` など） | 13 | E4 以降・範囲外 |
| 上のどれか（eval / binding を含む行） | 235 | |

| ソースに含む形（grep、上限） | ファイル数 |
|---|---:|
| 受け手なしの `eval(` / `eval "` | 310 |
| `instance_eval` に文字列 | 87 |
| `class_eval` / `module_eval` に文字列 | 103 |
| 受け手なしの `binding` | 170 |
| `.binding`（`Proc#binding` ほか） | 48 |
| `TOPLEVEL_BINDING` | 43 |
| `send(:eval` / `method(:eval` | 9 |
| `require 'fileutils'` | 41 |

### 1.3 順序

1. **E1** メタデータと印、`binding` の作り直し（土台。これだけでは数は増えない。`send(:binding)` / `Kernel.binding` の 1〜2 本）
2. **E2** eval の核 + `Kernel#eval(str [, binding, file, line])` + `Binding#eval`（51 本）
3. **E3** 文字列の `module_eval` / `class_eval` / `instance_eval`（161 本。核の上の薄い層なので E2 の直後）
4. **E4** Binding の持続（eval の新しい変数・`local_variable_set` の新しい名前）、`Proc#binding`、`TOPLEVEL_BINDING`（5 + syn-4 の 4 本）
5. **E5** eval のコードの cache（ループの eval で unit が漏れ続けるのを抑える）、引数なし `super` を eval の中で

本数だけなら E3 が最大だが、E3 は E2 の核（文字列をコンパイルして呼び出し元の文脈で走らせる）をそのまま使うので、核を先に作る。E2 と E3 は 1 回の agent で続けてもよい大きさ（E3 は cref と self の違いだけ）。

## 2. 中心の問題: SSA レジスタにある局所変数

### 2.1 いまの形

- 関数の局所変数は、ふつう SSA の値（`Loc::Ssa`）。レジスタは SSA の値の番号そのもの（`code.rs`、使い回さない）。ブロックが使う変数（`captured`）とフリップフロップの状態だけが、関数の環境（`NewEnv` で作る `Body::Env { parent, vars }`）に置かれ、`GetLocal` / `SetLocal(env, hops, index)` で読み書きされる。
- syn-4 の `binding`: ファイルの定数表に `binding` があれば、受け手・引数・ブロックの無い `binding` の呼び出しを含む関数（とそれを囲む関数、ブロックの中も）の局所変数を全部環境に置き（`binds`）、呼ぶ直前に環境と名前の文字列を隠しのグローバルに置く（`binding_setup`）。

### 2.2 案

| 案 | 中身 | eval しないコードの費用 | 互換 |
|---|---|---|---|
| A. 呼び出し位置の名前で印（推奨） | `eval` 系・`binding` の呼び出しを含む関数だけ全部の局所変数を環境に | 0（印の付いた関数だけ遅くなる） | 別名・`send` で来た eval は、レジスタの変数に触れない（2.4） |
| B. いつも環境 | ブロックを作る関数や全部の関数で、局所変数を環境に | 大きい: `GetLocal` / `SetLocal` はヒープの読み書き。loop ベンチはトップレベルの `while` なので直撃する | 完全 |
| C. deopt 風の実体化 | pc ごとの「名前 → レジスタ」の表を持ち、eval のときにレジスタから読む | 0（表の大きさだけ） | 読むだけ。書き戻しは、呼び出しのあとの SSA の値を差し替えられないので不可。逃げた Binding が後の書き込みを見られない |
| D. eval の前後だけ spill / fill | 呼び出しの直前に環境へ書き、直後に読み戻す | 印の関数のホットな所は速いまま | `binding` や eval の中で作ったブロックが逃げると、後の書き込みが見えず結果が違う。`eval` だけの関数でも `eval("proc { x }")` で壊れる |

推奨は **A**。saruby も A（`compile.rs` の `analyze_rec` が `eval`・`binding`・`local_variables`・文字列の `*_eval` で `mark_all_captured`）。C は 2.4 の「別の道で来た eval」の読みだけを救う将来の上乗せとして記録する（いまはしない）。D は正しさを落とすので採らない。

### 2.3 印の条件

ファイルの定数表に次の名前のどれかがあるときだけ走査する（prelude は走査しない。いまの `binding_cst` と同じ考え）:

- 呼び出しの名前が `eval` / `instance_eval` / `class_eval` / `module_eval` で、**引数が 1 つ以上**（受け手は問わない: `Kernel.eval(s)`・`b.eval(s)`・`Foo.class_eval(s)` も）。ブロック形（引数 0）は印にしない（`Class.new { }`・`class_eval do … end` は多いので、ここで費用を出さない）
- 受け手なし・引数なしの `binding`

印の付いた関数と、それを囲む関数（ブロックの外のメソッド・トップレベル。`def` / `class` の中は別）の局所変数を全部環境に置く（いまの `has_binding` / `binds` を一般化）。

CRuby では文字列の `instance_eval` / `class_eval` も呼び出し元の局所変数を読める（4 章）ので、これも印に入れる。`b.eval(s)`（Binding が明示）は呼び出し元の変数を要らないが、静的には区別できないので印にする（その関数が少し遅くなるだけで、結果は変わらない）。

### 2.4 別の道で来た eval / binding（互換を落とす所）

`send(:eval, s)`・`__send__`・`public_send`・`alias e eval`・`method(:eval).call(s)`・`send(:binding)`・`Proc#binding`・`TOPLEVEL_BINDING`（印の無いトップレベル）では、呼び出し元の関数に印が無く、局所変数の一部はレジスタにある。

決まり（推奨、7 章の問い 1）:

- Binding の名前の層は**全部の名前**を持つ（メタデータにレジスタの変数も名前だけは載る）。prism にも全部の名前を渡すので、parse の結果（局所変数か、メソッド呼び出しか）は CRuby と同じになる。
- eval のコンパイラは、外の層の変数を読む・書くノードに来て、その変数がレジスタにあれば、コンパイルを止めて `NotImplementedError`（例: `eval cannot see local variable 'x' of Object#m: it is kept in a register (call eval directly, not through send or an alias)`）。走らせる前なので副作用は無い。
- `Binding#local_variable_get` / `set` も同じ変数で同じ `NotImplementedError`。`local_variables` / `local_variable_defined?` は名前だけで答えられるので CRuby と同じ。
- 環境にある変数（ブロックが使っている変数）・eval の中の新しい変数・メソッドや定数だけのコードは正しく走る。

照合先で確かめた（4 章）: CRuby では `send(:eval, "x = 2")` も呼び出し元の `x` を書き換える。garuby はここを `NotImplementedError` にする。t/hand でこの形は 9 本（grep の上限）。

## 3. 作り

### 3.1 コンパイラが残すメタデータ（`ScopeInfo`、side table）

prelude 以外の関数ごとに `Vm::scopes: HashMap<u32 /* FuncId */, ScopeInfo>`（`sigs` と同じ置き方。`FuncInfo` は呼び出しの経路で読むので太らせない）:

```rust
struct ScopeInfo {
    parent: Option<FuncId>,          // 字句的に外の関数（ブロックの外のメソッドなど）。メソッド・クラス本体・トップレベルは None
    locals: Vec<(Sym, Slot)>,        // prism の局所変数の表の順。隠しの名前（フリップフロップ・匿名 * / **）は除くか印を付ける
    env_reg: Option<u32>,            // 自分の環境（NewEnv の値）のレジスタ。無ければ None
    for_body: bool,                  // for のブロック（prism の深さに数えない）
}
enum Slot { Env(u32), Reg }          // 自分の環境の何番目か / レジスタ
```

- レジスタは SSA の値の番号なので、`NewEnv` の値のレジスタは関数の中で 1 つに決まり、入口のブロックで書かれる（eval / binding の呼び出しより前）。**将来レジスタ割り付け（design.md 6.5）を入れるときは、この値を動かさないか、フレームの固定の位置に置く**（その段の注意として残す）。
- 自分の環境が無いブロックの「見える環境」は、フレームの外の環境の slot（`regs[base + nregs]`、`invoke_block` が `br.env` を書く所）。メソッドで環境が無ければ nil。
- 名前の層（Binding が持つ）は、`func` から `parent` をたどり、各関数の `locals` を集めたもの。`hops` は「環境を持つ関数」だけ数える（いまの `var_in` と同じ数え方）。

### 3.2 Binding

`Body::Binding(BindingData)` を足す（いまは `Body::Plain` に隠しの ivar `#env` / `#names` / `#self` / `#extra`）:

```rust
struct BindingData {
    env: Value,            // いちばん内側の環境（eval の層があればそれ）
    self_v: Value,
    blk: Value,            // 呼び出し元のフレームのブロックを Proc にしたもの、または nil（E4。eval の中の yield 用）
    func: FuncId,          // 名前の層の起点（呼び出し元の関数）
    dyn_levels: Vec<Vec<Sym>>, // この Binding への eval・local_variable_set で足した層、内側が先。各層が env の鎖の 1 段
    cref: Cref, method: (ClassId, Sym), home: u64,
    file: u32, line: u32,
}
```

- GC: `env`・`self_v`・`blk` をコレクタが forward する（heap.rs の `forward_fields` に 1 腕）。ほかはヒープの値でない。
- `Kernel#binding`（受け手なし）は、呼び出し元のフレーム（`ec.frames` で builtin でない一番上、`caller_place` と同じ探し方）の `func`・`base`・`cref`・`method`・`home` と、`ScopeInfo::env_reg` から作る。コンパイラの `binding_setup` と隠しのグローバルは消す。
- `local_variable_set` の新しい名前（いまの `#extra`）は `dyn_levels` の一番内側の層に足す（その層の `Body::Env` の `vars` を伸ばす。コンパイル済みのコードは添字で読むので、末尾に足すのは安全。eval のコードの cache は層の形をキーに入れる、3.5）。

### 3.3 eval のコンパイル

1. 文字列を取る（`to_str`、無ければ `TypeError: no implicit conversion of X into String`）。Binding の引数は Binding か nil（ほかは `TypeError: wrong argument type X (expected binding)`）。
2. 名前の層を作る: 明示の Binding ならそれ、無ければ呼び出し元のフレームから（3.2 と同じ）。
3. prism に `ParseOpts { scopes: 層の名前（外が先）, filepath, line }` で parse（`prism_opts.rs` に `scopes` がもうある）。エラーは `load_source` と同じ `format_errors` で `SyntaxError`（ファイル名は 4.3）。
4. `compile_eval`（`compile_unit` の兄弟）: `Compiler::envs` / `for_envs` に外の層を前もって入れる（この parse の定数表の `Cst` に名前で引き直す。レジスタの変数は「触れたらエラー」の印で入れる）。最上位の関数は `Scope::Block`、局所変数は全部自分の層（`binds` と同じ）。**自分の層の環境は builtin が走らせる前に作って、外の環境の slot に渡す**（最上位の関数は `NewEnv` を出さず、`OuterEnv` を自分の環境として使う。コンパイラに 1 つ印を足すだけで、命令は増えない）。こうすると builtin が戻ったあと、その環境を Binding に渡せる。
5. `CompileError` は `load_source` のように process を終わらせず、`NotImplementedError` として raise する（eval は `rescue` されうる）。
6. 出来た unit を `add_unit`（`require` と同じ、docs/require.md 1.3）。

### 3.4 走らせ方

`yield_under`（vm.rs、`class_exec` の道）と同じく `BlockRef` を積んで `invoke_block` で走らせる:

| `BlockRef` | 値 |
|---|---|
| `func` | eval の最上位 |
| `self_v` | 呼び出し元 / Binding の self（`instance_eval` は受け手） |
| `env` | 3.3 の 4 で作った新しい層（新しい変数が無ければ Binding の環境そのもの） |
| `outer` | 呼び出し元のフレームの `blk`（eval の中の `yield`） |
| `home` | 呼び出し元のフレームの `home`（eval の中の `return` がメソッドから戻る） |
| `method` | 呼び出し元のフレームのメソッド（`__method__`、引数ありの `super`） |
| `cref` | 呼び出し元の cref（`module_eval` / `instance_eval` は 4.2） |
| `lambda` | false |

フレームの形・呼び出しの経路は変えない（eval は Rust から入る入れ子の `run`、docs/frames.md 3.1）。

### 3.5 コードの寿命

- unit は `Box::leak`（docs/require.md 1.6）。eval は呼ぶたびに unit・関数の番号・send の site・ファイルの番号を足すので、`100_000.times { eval("1") }` で伸び続ける。
- E5 で cache を入れる: キーは（ソースのバイト列, ファイル名, 行, 種類〔eval / module_eval / instance_eval〕, `func`, `dyn_levels`）。同じ場所の同じ文字列は 1 回だけコンパイルする。違う文字列が続く場合は漏れが残る（コードの GC は require.md 8.2 の項、範囲外）。E2 の段では cache 無しで、テストを有限の回数にする。

## 4. 意味論（CRuby master、2026-12-06 にこの機械で確かめた）

### 4.1 変数

- `def m; eval("x = 1"); eval("defined?(x)"); end` → nil（暗黙の Binding は毎回新しい。新しい変数は残らない）
- `b = binding; b.eval("x = 1"); b.eval("x")` → 1、`b.local_variables` → `[:x, :b]`（同じ Binding では残る、新しい層が先）
- `b.eval("qq = 1")` のあと呼び出し元の `defined?(qq)` → nil
- `eval("y = 7")` は呼び出し元の `y` を書き換える。ブロックの中の `eval("a += i")` もメソッドの `a` を書き換える
- `local_variable_set` で既存の変数は呼び出し元に書かれる
- `send(:eval, "x")` / `Kernel.eval("x")` / `method(:eval).call("x")` / `send(:binding)` も呼び出し元の変数を読み書きする（garuby は 2.4）
- `Proc#binding.local_variable_get(:x)` は Proc を作ったスコープの変数（捕まえていない変数も）を読む

### 4.2 self・cref・定義先

- `eval`: self・cref・定義先・既定の可視性は呼び出し元のまま（クラス本体で `private` の後に `eval("def pv; end")` → private）。`Module.nesting` も呼び出し元
- 文字列の `class_eval` / `module_eval`: self と定義先はそのモジュール。**cref はそのモジュールを字句的に積む**（`Foo.class_eval("Module.nesting")` → `[Foo]`、`Foo.class_eval("Z")` で Foo の定数が見える。ブロック形は `[]`、いまの `eval_scope` と違う）。既定の可視性は public から
- 文字列の `instance_eval`: self は受け手、`def` は特異メソッド（`1.instance_eval("def im; end")` → `TypeError: can't define singleton`）、定数は受け手のクラスから（`Foo.new.instance_eval("Module.nesting")` → `[Foo]`、`K` が見える）
- `eval` は `to_str` を呼ぶ。`eval("")` → nil

### 4.3 ファイル・行・backtrace

- 既定のファイル名は `(eval at FILE:LINE)`（呼び出し元の場所）、`__LINE__` は 1 から。引数の file / line を与えればそれ（`eval("[__FILE__, __LINE__]", nil, "foo.rb", 10)` → `["foo.rb", 10]`）
- backtrace の段: `(eval at oracle.rb:27):1:in 'Object#m9'`、その下に `oracle.rb:27:in 'Kernel#eval'`、`oracle.rb:27:in 'Object#m9'`。label は**呼び出し元の label**（ブロックなら `block (2 levels) in <main>`、クラス本体なら `<class:Foo>`）。`module_eval` は `mf.rb:7:in 'block in <main>'`・`in 'Module#module_eval'`、`instance_eval` は `in 'BasicObject#instance_eval'`
- garuby: eval の最上位の関数の名前・`block_level` は呼び出し元の関数から写す（cache のキーに `func` があるので一意）。`"block in"` を前に足さない印を `ScopeInfo` か `Code` に 1 つ
- SyntaxError の文面: `(eval at F:L):1: syntax errors found` と prism の行（`load_source` の `format_errors` と同じ。line を与えればその行）

### 4.4 脱出

- `eval("return 3")` はメソッドから 3 で戻る（`home` を呼び出し元のものにすれば、Proc の `return` と同じ道で Kernel#eval の builtin のフレームを越えて戻る）
- `eval("next 1")` / `eval("break 1")` は SyntaxError（`Invalid next` / `Invalid break`。prism が出す）。eval の中のループの `break` は普通に動く
- `eval("yield")` は呼び出し元のメソッドのブロックを呼ぶ（`outer`）
- `eval("super")`（引数なし）も CRuby では動く。garuby は E5 まで `NotImplementedError`（コンパイラの `method_params` が要る。メタデータの `sigs` から作り直せる）

### 4.5 Fiber

- eval は今のコンテキスト（`ec`）の入れ子の `run` で走るので、eval の中の `Fiber.yield` は saruby 式の切り替え（docs/frames.md 8）でそのまま動く見込み。E2 のテストに入れる
- Binding は環境を持つふつうのヒープのオブジェクト。別の Fiber で `b.eval` しても、層の環境を読むだけ（フレームのレジスタは読まない）。ただし**暗黙の Binding・`Kernel#binding` は呼び出し元のフレームのレジスタ（`env_reg`）を読む**ので、今のコンテキストのフレームだけを見る（`ec.frames`）。これは正しい（呼び出し元は同じ Fiber にいる）

### 4.6 GC の rooting（docs/gc.md の決まり）

- 文字列は先に Rust の `Vec<u8>` に写す（parse とコンパイルの間はヒープの値を持たない）。コンパイルはヒープに割り当てないが、SyntaxError は割り当てるので、その後に読むものは引数のレジスタ（`vm.arg(&a, i)`）から読み直す
- 新しい層の環境は、親（Binding の環境）を割り当ての引数として渡す（割り当て中のオブジェクトの中身はコレクタが forward する）。作った後は `push_root` し、`BlockRef` に入れるときに root から読む。走り終わったら Binding（引数のレジスタにある）に書いてから `pop_root`
- `BlockRef` の `self` と環境は `blocks` にあるので root（docs/gc.md）
- 呼び出し元のフレームの環境・self は `ec.regs`（root）から、割り当ての後に読み直す

### 4.7 同じ Binding での入れ子の eval（sem-3、2026-12-24）

`b.eval("x = 1; b.eval(%q(x = 2)); p x")` は 2。新しい層（環境と関数）は、eval のコードを走らせる**前に** Binding に付ける（CRuby の `eval_make_iseq` の後の `vm_bind_update_env` と同じ）。前は走らせた後に付けていたので、中の eval が外の eval の新しい変数を見られず、中で足した層も消えていた。

## 5. eval しない関数への影響

- **実行時: 0**。`CFrame`・`invoke`・`run`・`FuncInfo` に触らない。`ScopeInfo` は side table で、`binding` / `eval` のときだけ読む。BASSAN の命令は増えない（いまの `binding_setup` の `SetGlobal` 2 つは無くなる）。
- **コンパイル: 名前を持つファイルだけ**。定数表に 2.3 の名前が無ければ走査しない（fileutils.rb は `module_eval` を持つので、読み込むときに 1 回走査が増える）。`ScopeInfo` を作るのは prelude 以外の関数（起動に効くのは主のスクリプトの関数の数だけ）。
- **確かめ方（各段の関門）**: fib / tak / loop / gcd（perf-1 の trials の版）は 2.3 の名前を持たないので、`--dump-code` が段の前と同じであること（diff が空）と、`perf stat -e instructions:u -r 3` が段の前と ±0.01 % に入ること。起動は EMPTY.rb（`nil`）で `-r 5`、`ScopeInfo` で増えるのは数 K 命令以内の見込み（未計測、E1 で測る）。
- 印の付いた関数は遅くなる（全部の局所変数がヒープの環境）。これは CRuby との互換の費用で、ベンチには出ない。t/hand で eval を使うファイルは速さを測らない。

## 6. `unsafe`

要らない。Binding は `Body` の 1 つ（safe な enum の腕）、環境は既存の `Body::Env`、コードは既存の `add_unit`。prism の parse は既存の FFI の道（`prism.rs`）を通るだけで、`unsafe` の数は増えない。

## 7. user への問い

**決定（user 2026-12-26「あ、飲む、です」）: 問い 1 と 2 は、いまの動きを CRuby との違いとして受け入れる。** `send(:binding)`・別名や `method(:eval)` で来た eval と、
ブロックが使っていない変数を読む `Proc#binding` は、レジスタの変数に触れると `NotImplementedError` のまま（問い 1 は (a)、問い 2 は (b)。`PROC_BINDING_ALL_LOCALS` は false）。
理由: 直接書いた `binding` / `eval` は動き、黙って違う値は返さず、ほかのコードが遅くならない。問い 3 と 4 は既定で作ったまま、返事はまだ。

1. **別の道（`send(:eval)`・`alias`・`method(:eval)`）で来た eval が、印の無い関数のレジスタにある局所変数に触れたとき、`NotImplementedError` にしてよいか**（はい / いいえ）。
   - 何が起きるか: 印は呼び出し位置の名前で付けるので、名前の違う呼び出しでは呼び出し元の変数の一部がレジスタにあり、eval から読み書きできない。t/hand では最大 9 本。
   - 選択肢: (a) 変数名を出して `NotImplementedError`（走らせる前に止まる。rescue されれば次へ進む）/ (b) saruby のように見えないことにする（`NameError` か、書き込みが黙って消える＝間違った結果）/ (c) 定数表に `:eval` がある（Symbol を含む）ファイルの、`send` 系を呼ぶ関数も全部印にする（そのファイルだけ遅くなる、`send` は多いので広く効く）。
   - おすすめ: (a)。黙って違う結果にならず、費用も 0。(c) は後から足せる。
   - 返事が無い間: (a) で作る。
2. **`Proc#binding` のために、`.binding` を含むファイルでは、ブロックを作る関数の局所変数を全部環境に置いてよいか**（はい / いいえ）。
   - 何が起きるか: ブロックが捕まえていない外の変数は、ブロックを作ったフレームのレジスタにあり、`Proc#binding` から読めない（syn-4 の 4 本: `proc_binding_locals` ほか）。
   - 選択肢: (a) はい: そのファイルだけ、ブロックを作る関数が遅くなる（ベンチには `.binding` が無いので影響なし）/ (b) いいえ: 捕まえた変数だけ読め、ほかは 2.4 と同じ `NotImplementedError`。
   - おすすめ: (a)。費用がそのファイルに閉じ、`Proc#binding` の互換が CRuby と同じになる。
   - 返事が無い間: E4 までは関係しない。E4 の agent には (b) で作らせ、(a) は印の条件を 1 つ足すだけなので返事の後で足す。
3. **`TOPLEVEL_BINDING` は、主のスクリプトが `TOPLEVEL_BINDING` の名前を持つときだけトップレベルの局所変数を全部環境に置く、でよいか**（はい / いいえ）。
   - 何が起きるか: いつも置くと、トップレベルの `while` で回る loop ベンチがヒープの読み書きになって遅くなる。名前を持つときだけなら、ほかのファイル（erb・irb など）から `TOPLEVEL_BINDING` で主のスクリプトの変数に触れたときだけ 2.4 の `NotImplementedError` になる。
   - 選択肢: (a) 名前を持つときだけ（ベンチは変わらない）/ (b) いつも（互換は完全、loop が遅くなる。どれだけかは未計測）。
   - おすすめ: (a)。t/hand の 5 本は主のスクリプトに名前がある形。
   - 返事が無い間: (a) で作る。
4. **eval のコードは、E5 の cache（同じ場所の同じ文字列を使い回す）を入れたうえで、違う文字列のコードは漏れたままにしてよいか**（はい / いいえ）。
   - 何が起きるか: unit は `Box::leak` で解放されない（require と同じ）。`eval("x#{i}")` のように毎回違う文字列だと、コードと関数の表が伸び続ける。
   - 選択肢: (a) cache だけ（漏れは残る。rubyharness のテストの回数なら問題ない見込み）/ (b) コードを GC できる形（require.md 8.2）をいま設計する（大きい作業、呼び出しの経路の表に触る）。
   - おすすめ: (a)。漏れは todo に記録し、長く走るプログラムで問題になってから (b)。
   - 返事が無い間: (a) で作る。

## 8. 実装の段（1 段 = agent 1 回、各段 1〜3 項目）

各段の関門: CLAUDE.md の「関門」（警告 0、`cargo test`、`CAT=…` の rubyharness、触った命令の `--dump-code`）と 5 章の命令数。テストは `crates/garuby/tests/rb/*.rb` に足し、`.expected` は CRuby master で作る。各段の後で 1.1 の手順で数え直し、抜けた本数と次の止まりを todo に書く。

### E1 メタデータと印、`binding` の作り直し（中核・コンパイラ）— 済み（eval-2、下の記録）

1. コンパイラが `ScopeInfo`（3.1）を prelude 以外の関数ごとに残し、`Vm::scopes` に入れる
2. 印の条件を 2.3 に広げる（`binding_cst` を名前の集合に）
3. `Body::Binding`（3.2）と、フレームとメタデータから作る `Kernel#binding`。`binding_setup` と隠しのグローバルを消す。`send(:binding)`・`Kernel.binding` は 2.4 の決まり
- テスト: 既存の `binding_locals.rb` がそのまま通る、`binding_send.rb`（`send(:binding)` で環境にある変数は読め、レジスタの変数は `NotImplementedError`、`local_variables` は全部の名前）、`binding_gc.rb` を STRESS で
- 測る: fib / tak / loop / gcd の `--dump-code` が同じ、命令数、EMPTY.rb

**E1 の記録（eval-2、2026-12-06 JST、基準 `e0c0ecc`）**: 入った。BASSAN の命令・`run`・`CFrame` / `invoke` / `FuncInfo` には触っていない。`unsafe` は増えていない。
- 設計から変えた所:
  - `ScopeInfo` は `Vm::scopes` に写さず `Unit::scopes` に置き、`Vm::scope_info(func)` が `units` から引く（`add_unit` で写す費用を起動に足さない）。`Slot` / `ScopeInfo` は compile.rs。
  - `env_reg` は `new_env` の値だけ（関数の入口のブロックの命令から、`finish` の後の番号で取る）。自分の環境が無いブロックは 3.1 のとおりフレームの外の環境の slot（`regs[base + nregs]`）を読む（`Vm::caller_binding`）。
  - `BindingData` は E1 では `env`・`self_v`・`func`・`cref`・`method`・`home`・`file`・`line` だけ。`blk` と `dyn_levels` は E4（`local_variable_set` の新しい名前は前と同じ隠しの ivar `#extra`）。
  - レジスタの変数の文面は `Binding cannot see local variable 'x': it is kept in a register (call binding directly, not through send or an alias)`（2.4 の「of Object#m」は付けていない。label を作る道が builtin から無いため。E2 で eval の文面と揃えるときに足す）。`local_variable_defined?` は名前だけで true。
  - `Kernel.binding` は起動で Kernel の特異クラスに 1 つ足した（`send(:binding)` は private の Kernel#binding に届く）。
  - 印（2.3）: `binding`（受け手・引数・ブロック無し）、`eval` / `instance_eval` / `class_eval` / `module_eval`（引数あり、受け手は問わない）。名前の集合は `MARK_NAMES`、ファイルの定数表に無ければ走査しない（前の `binding_cst` と同じ）。
- 関門（この worktree の release、2026-12-06 JST）:
  - 警告 0（`cargo build --release`・`cargo test`）。`cargo test`（debug と release）通る。`tests/rb/binding_send.rb`・`binding_gc.rb` を足した（`.expected` は CRuby master。レジスタの変数は `reg` で「CRuby の値か NotImplementedError」を true にし、文面は `tests/run.rs` の `errors`）。3 本とも `GARUBY_GC_STRESS=1` でも通る。
  - `--dump-code`: fib / tak / loop / gcd / empty とも前後で同じ（diff 空）。
  - 命令数（`perf stat -e instructions:u`、bench は `~/ruby/src/trials/2026-12-01-garuby-sp4-perf/bench/`、各 -r 3、empty は -r 5、ばらつき 0.00 %）: fib 18,918,729,051 → 18,918,731,684、tak 61,030,627,456 → 61,030,632,759、loop 12,416,870,908 → 12,416,874,426、gcd 10,839,440,250 → 10,839,446,653（どれも +0.0001 % 未満）。起動（empty.rb）16,779,354 → 16,783,210（+3.9K、+0.02 %。主のスクリプトの関数の `ScopeInfo` と `Kernel.binding`）。
  - rubyharness `make test CAT=binding`（t/hand の 10 本）: PASS 行 18 → 24（FAIL 142 → 136）。`CAT=eval`: 1 → 1（変わらず）。
- 確かめていないこと: `make test` の全体と STRESS の全体（回していない）。t/hand の 1.1 の数え直し（E1 だけでは数は増えない見込みのため、していない）。

### E2 eval の核と `Kernel#eval`（中核）— 済み（eval-3、下の記録）

1. `compile_eval`（3.3）: prism の `scopes`、`envs` の前詰め、レジスタの変数のエラー、自分の層の環境を外から受ける最上位、`CompileError` を `NotImplementedError` に
2. `Kernel#eval(str [, binding, file, line])` と `Binding#eval`（3.4 の `BlockRef`）、引数の型の検査、ファイル名と行、SyntaxError の文面、backtrace の label（4.3）
3. eval の新しい変数の層を明示の Binding に残す（4.1 の最初の 3 つ。E4 の `local_variable_set` の統一の前でも、eval の層だけは入れる）
- テスト: `eval_basic.rb`（4.1・4.3・4.4 の例をそのまま。`return`・`yield`・`next` の SyntaxError・入れ子の eval・ブロックの中の eval）、`eval_fiber.rb`（eval の中の `Fiber.yield`）、`eval_dynamic.rb`（`send(:eval)` の `NotImplementedError` と、変数に触れない場合は動くこと）
- rubyharness: 51 本の数え直し

**E2 の記録（eval-3、2026-12-06 JST、基準 `2ecae90`）**: 入った。BASSAN の命令・`run`・`CFrame` / `invoke` / `FuncInfo` / 呼び出しの経路には触っていない（vm.rs に足したのは builtin から呼ぶ `run_eval` と、`frame_label` から切り出した `func_label` だけ）。`unsafe` は 29 のまま。7 章の問い 1 は (a)、問い 4 は E2 では cache 無し。
- 作り（3.3 / 3.4 から変えた所と理由）:
  - `dyn_levels` は作らなかった。eval の最上位の関数の `ScopeInfo`（`parent` = Binding の `func`、`locals` = 新しい変数、`own_env` = true）がその層の役をする。明示の Binding への eval の後は、Binding の `env` を新しい層の環境に、`func` を eval の最上位に置き換える。名前の層は `func` から `parent` をたどるだけで、`local_variables`（新しい層が先）・`local_variable_get` もそのまま動く。
  - `ScopeInfo` に 2 つ足した: `own_env`（環境を自分で作らず渡される＝eval の最上位。鎖の 1 段に数える）、`for_body`（prism の scope に数えない）。
  - prism の `scopes` は外が先で、**一番内側の scope が eval のコード自身の scope**（空を 1 つ足して渡す。saruby と同じ）。足さないと外の変数の深さが 1 つずれる。
  - コンパイラ: `compile_unit` の前後を `Compiler::new` / `finish` に分け、`compile_eval` が使う。外の層は `envs` に前詰め（環境の変数だけ。環境を持つが参照される名前が無い層には鎖の段を数えるための隠しの名前 `EVAL_STEP` を 1 つ入れる）。レジスタの変数は `eval_regs` に入れ、`var()` が見つけたら `CompileError`（line 0 = 文面そのまま）→ `NotImplementedError: eval cannot see local variable 'x' of Object#m: it is kept in a register (call eval directly, not through send or an alias)`。eval の最上位は印が無くても全部の局所変数を環境に置き、`NewEnv` を出さず `OuterEnv` を自分の環境として使う（命令は増えない）。
  - 引数なし `super` は eval の中では `method_params` が空なので `not supported yet: super without arguments in eval`（E5）。
  - コンパイルに失敗したときは、その unit の新しい文字列を `CompileState::strings` から消す（eval は rescue されてプログラムが続くので、後の unit が存在しない番号を使わないように）。
  - label: eval の最上位の名前・`block_level` は Binding の関数のものを写す（`(eval at f.rb:53):1:in 'Object#m9'`、下に `in 'Kernel#eval'`。CRuby と同じ文字列になった）。
  - `Kernel.eval`（Kernel の特異クラス）も起動で定義した。`Binding#eval` は Binding のクラスを作るときに定義する。
- テスト: `tests/rb/eval_basic.rb`（4.1・4.3・4.4、引数の検査、`to_str`、入れ子の eval、ブロックの中、クラス本体の `private` の後の `def`）、`eval_fiber.rb`（eval の中の `Fiber.yield`、別の Fiber で明示の Binding に eval、50 回の eval の GC）、`eval_dynamic.rb`（`send(:eval)`・`alias`・`method(:eval)`: レジスタの変数は `reg` で「CRuby の値か NotImplementedError」、環境にある変数と変数に触れないコードは動く）。`.expected` は CRuby master。3 本とも `GARUBY_GC_STRESS=1` で同じ出力。garuby だけの文面は出していないので `tests/run.rs` の `errors` は変えていない。
- 関門（この worktree の release、2026-12-06 JST）:
  - 警告 0（`cargo build --release`・`cargo test`）。`cargo test`（debug と release）通る。
  - `--dump-code`: fib / tak / loop / gcd / empty とも `2ecae90` と同じ（diff 空）。
  - 命令数（`perf stat -e instructions:u`、各 -r 3、empty は -r 5、ばらつき 0.00 %。前 = `2ecae90` の release を scratchpad で作ったもの）: fib 18,918,733,226 → 18,918,739,527、tak 61,030,632,748 → 61,030,639,750、loop 12,416,875,069 → 12,416,881,739、gcd 10,839,446,940 → 10,839,450,772（どれも +7K 以下、起動の差）。起動（empty.rb）16,783,055 → 16,786,690（+3.6K、+0.02 %。`Kernel#eval` / `Kernel.eval` の定義）。
  - rubyharness（`JOBS=2`）: `make test CAT=eval` PASS 行 1 → 54（FAIL 264 → 211）、`CAT=binding` 24 → 46（136 → 114）。
  - 1.1 の数え直し（`tools/why.rb`、`JOBS=2`、t/hand と t/syntax の 2824 本、前 = `2ecae90`、各 1 回）: ok 837 → 853（ok から落ちたもの 0、ok になったもの 16）。`Kernel#eval` の止まり 51 → 0: 15 本が ok、36 本は次の止まりへ。そのうち eval に関わるもの: Binding / Proc の `binding` が private（`Proc#binding` など、E4）3、文字列の `instance_eval`（E3）2、レジスタの変数の `NotImplementedError`（問い 1 の (a) のとおり。`kw_static_default_1019`・`symproc_eval_caller_locals_1123`）2、`b.eval("yield")`（E4 の `blk`）2、`SourceEncodingNode`（`__ENCODING__`）1、eval の中の引数なし `super`（E5）1、外の匿名の `*` / `**` / `...` の転送（prism の scope に転送の印を渡していない）1。ほかは eval と関係ない次の止まり（`frozen?`・`encoding`・`set_trace_func`・Regexp の stopgap など）。全体の上位は RationalNode 231、fileutils の `module_eval` 125（E3）、date / socket の require。
- 確かめていないこと: `make test` の全体と STRESS の全体（回していない）。
- 次の一手: E3（文字列の `module_eval` / `class_eval` / `instance_eval`。核は `binding.rs` の `eval` に Binding の self / cref を差し替える引数を足せば使える）。

### E3 文字列の `module_eval` / `class_eval` / `instance_eval`（中核）— 済み（eval-4、下の記録）

1. `need_eval_block` の文字列の腕を eval の核につなぐ。`module_eval` は cref を字句的に積む（`eval_scope` ではなく `class` 本体と同じ `cref_index`）、定義先はモジュール、可視性は public から。`instance_eval` は特異クラス（作れない値は `TypeError: can't define singleton`）
2. file / line の引数（fileutils の `__FILE__, __LINE__ + 1`）
- テスト: `class_eval_string.rb`（4.2 の例、fileutils と同じ形: ブロックの中の `module_eval(<<-EOS, __FILE__, __LINE__ + 1)` で `def` と引数ありの `super`）
- rubyharness: fileutils の 118 本と 43 本の数え直し

**E3 の記録（eval-4、2026-12-06 JST、基準 `10e75e8`、commit `a459ba5`）**: 入った。BASSAN の命令・`run`・`CFrame` / `invoke` / `FuncInfo` / 呼び出しの経路には触っていない。`unsafe` は 29 のまま。
- 作り（8 章の E3 から変えた所と理由）:
  - eval の核（`binding.rs` の `eval`）に `under: Option<Cref>` を足しただけ。呼び出し元の Binding を作り、self を受け手に、cref を `under` に差し替えて同じ道で走らせる（`string_eval_under`）。`home`・`method`・`outer`（`yield`）・label は呼び出し元のまま（CRuby も `return` はメソッドから戻り、`yield` は呼び出し元のブロックを呼び、backtrace の段は呼び出し元の label + `in 'Module#module_eval'` / `in 'BasicObject#instance_eval'`。照合先で確かめた）。
  - cref は `cref_in`（`class` 本体の表）を使わず、新しい表 `Vm::string_scopes` / `string_index`（キー: クラス・外の cref・instance かどうか）で別の番号を作る。理由: 既定の可視性を `class` 本体と同じ `home` で持つと、呼び出し元（`private` の後のクラス本体など）の可視性が入ってしまう（CRuby は public から）。`visibility_scope` がこの cref を `EVAL_SCOPE | cref` にし、走り終わったらその分を消す（`end_string_eval`、`yield_under` と同じ）。`crefs` の項は `(クラス, 外の cref)` なので、`Module.nesting`・定数の探索・定数の定義・クラス変数は `class` 本体と同じ道で動く。
  - `instance_eval` の cref のクラスは受け手の特異クラス（定数の定義と `def` の先、定数の探索は特異クラスの祖先から＝受け手のクラスの定数が見える）。`Module.nesting` は CRuby に合わせて受け手のクラス（特異クラスを作る前の `class_of`）を見せる（`StringScope::nest`）。特異クラスを作れない値（Integer・Float・Symbol）は cref のクラスを受け手のクラスにし、`def` と定数の定義を `TypeError: can't define singleton` にする（`StringScope::no_def`、`definee` が `Result` を返すようにした。`string_scopes` が空なら HashMap を引かない）。
- テスト: `tests/rb/class_eval_string.rb`（4.2 の例、可視性〔クラス本体の `private` の後でも public、文字列の中の `private`〕、`return` / `yield` / `__method__`、file / line、backtrace、SyntaxError のファイル名と行、引数の検査、クラス変数、`module_function`、`alias`、fileutils と同じ形のブロックの中の `module_eval(<<-EOS, __FILE__, __LINE__ + 1)` と引数ありの `super`、50 回の `class_eval`）。`.expected` は CRuby master。`GARUBY_GC_STRESS=1` でも同じ出力。パスは `rel` で相対にした（`tests/run.rs` はフルパスで走らせる）。
- 関門（この worktree の release、2026-12-06 JST）:
  - 警告 0（`cargo build --release`・`cargo test`）。`cargo test` 通る（10 本、171 秒）。
  - `--dump-code`: fib / tak / loop / gcd / empty とも `10e75e8` と同じ（diff 空）。
  - 命令数（`perf stat -e instructions:u`、各 -r 3、empty は -r 5、ばらつき 0.00 %。前 = `10e75e8` の release を scratchpad で作ったもの）: fib 18,918,814,429 → 18,888,883,388（−0.16 %）、tak 61,030,636,371 → 60,931,433,985（−0.16 %）、loop 12,416,880,985 → 12,416,887,100（+6K）、gcd 10,839,450,039 → 10,836,456,021（−0.03 %）。fib / tak / gcd の減りは `--dump-code` が同じなのでコードの配置か `slow_op` の生成の違いと見ている（原因は確かめていない。改善とは言わない）。起動（empty.rb）16,775,091 → 16,780,363（+5.3K、+0.03 %。足したのは空の HashMap 2 つだけで、差の中身は確かめていない）。
  - rubyharness（`JOBS=2`、前 = `10e75e8`）: `make test CAT=eval` PASS 54 → 109（FAIL 211 → 156）、`CAT=class` 313 → 340（145 → 118）、`CAT=instance` 24 → 97（137 → 64）、`CAT=module` 274 → 282（193 → 185）。fileutils を使うファイルは大半が `cov_*` で、下の数え直しで見た。
  - 1.1 の数え直し（`tools/why.rb`、`JOBS=2`、t/hand と t/syntax の 2829 本、各 1 回）: ok 854 → 889（ok から落ちたもの 0、ok になったもの 35）。文字列の `*_eval` の止まり 176 → 0。そのうち fileutils.rb:2666 の 126 本は ok 1、89 本が次の `tmpdir.rb:30` の `File.expand_path`（`Dir.tmpdir`）で止まる（新しい最大の止まり、RationalNode 231 に次ぐ 2 位）。ほかの 50 本は 34 本が ok、残りは `Binding#dup`・`method_defined?` の 2 引数・`frozen?`・Bignum・`TOPLEVEL_BINDING`（E4）・`b.eval("yield")`（E4）など eval の外の次の止まり。
- 確かめていないこと: `make test` の全体と STRESS の全体（回していない）。特異クラスをもう持つ受け手の `instance_eval` の `Module.nesting`（CRuby の CLASS_OF は特異クラスを返すはず。garuby は `class_of` が特異クラスを返すのでたぶん同じだが、照合していない）。

### E4 Binding の持続・`Proc#binding`・`TOPLEVEL_BINDING` — 済み（eval-5、下の記録）

1. `local_variable_set` の新しい名前を `dyn_levels` に統一（`#extra` を消す）、Binding に呼び出し元のブロック（`blk`）を Proc にして持たせる（`b.eval("yield")`）
2. `Proc#binding`（`ProcData` の `env` と `func` の `parent` から。7 章の問い 2）
3. `TOPLEVEL_BINDING`（7 章の問い 3。定数は最初の参照で作る: 起動で Binding のクラスを作らない、いまの `define_class` の考え）
- テスト: `binding_persist.rb`、`proc_binding.rb`、`toplevel_binding.rb`

**E4 の記録（eval-5、2026-12-06 JST、基準 `adfd835`）**: 入った。BASSAN の命令・`run`・`CFrame` / `invoke` / `FuncInfo` / 呼び出しの経路には触っていない（`slow_op` の `GetConstant` / `GetConstantFrom` の見つからない腕と `defined?` に `TOPLEVEL_BINDING` の分岐を足しただけ）。`unsafe` は 29 のまま。7 章の問い 2・3 は返事が無いので既定（問い 2 は (b)、問い 3 は (a)）。
- 作り（8 章の E4 から変えた所と理由）:
  - `dyn_levels` は作らなかった（E2 と同じ考え）。`local_variable_set` の新しい名前は、空のコードをその名前を持つ層として `compile_eval` し（prism の一番内側の scope にその名前を渡す。`ProgramNode` の局所変数になる）、1 変数の新しい環境（親 = Binding の環境）を作って Binding の `env` / `func` をそれに置き換える。eval の新しい変数と同じ「層 = eval の最上位の関数の `ScopeInfo`」なので、`lookup`・`local_variables`・後の `eval` は何も変えずに動く。名前ごとに層が 1 つ（CRuby の rb_binding_add_dynavars と同じ）なので、`dup` した Binding の片方に足しても他方は変わらない。`#extra` の ivar と `Place::Extra` は消した。費用: 新しい名前ごとに unit が 1 つ漏れる（eval と同じ、3.5）。キーワードの名前（`:if`）も CRuby と同じく使える（ソースを書かないので parse に通る）。
  - `BindingData` に `blk`（呼び出し元のフレームのブロックを `block_to_proc` した Proc、または nil）を足した。GC は `each_value_mut` で forward。`run_eval` は明示の Binding のとき `blk` を `push_proc` して `outer` にする（暗黙のときは今までどおりフレームのブロック）。
  - `Proc#binding`（Proc のクラスに起動で 1 つ定義）: `func` = Proc の関数の `ScopeInfo::parent`（ブロックを作った関数）、`env` = Proc の `env`、self / cref / method / home / `blk`（= `outer`）は Proc から。`&:sym` の Proc は CRuby と同じ `ArgumentError: Can't create Binding from C level Proc`。
  - `TOPLEVEL_BINDING`: `Vm::lazy_const`（cold）が最初の参照で作り、Object の定数に入れる。主のスクリプト（`compile::SCRIPT`）の最上位のフレームをこのコンテキストの `ec.frames` から探し、その環境・self・home（`return` でスクリプトが終わる、CRuby と同じ）で作る。見つからない（スクリプトの前、Fiber の中）ときは環境なし・名前だけ。`defined?(TOPLEVEL_BINDING)` は作る前から "constant"。
  - `Kernel#local_variables`（呼び出し元の関数の名前の層）を足した（`pr.binding.eval("local_variables")` の次の止まり）。
  - `Binding#dup` / `clone`: `Kernel#dup` の腕に `Body::Binding` を足した（同じ環境を共有する。新しい名前は層を足すので互いに見えない）。
  - `binding` が private の件: E2 / E3 の数え直しの 3 本（`binding_eval_backref_arity_1019`・`dm_super_escaped_proc_1019`・`eval_def_exec_binding_1028`）はどれも `Proc#binding` を呼んでいて、Kernel#binding（private）に落ちていただけ。Proc#binding を入れて解消した。
- **既定の切り替え（それぞれ 1 つの条件）**: `compile.rs` の定数 `PROC_BINDING_ALL_LOCALS`（問い 2。false = (b)、true = (a): `binding` の名前を持つファイルで、ブロックを作る関数の局所変数を全部環境に置く〔`has_block`〕）と `TOPLEVEL_BINDING_ALWAYS`（問い 3。false = (a)、true = (b): 主のスクリプトの最上位をいつも全部環境に）。どちらも `Compiler::new` で `proc_binding` / `toplevel_binding` を決め、`function` の `binds` の 1 項になる。両方 true にした別のビルドで、(a) の `Proc#binding` が捕まえていない変数を読めること（`proc_binding.rb` が CRuby と同じ出力）、(b) の `TOPLEVEL_BINDING` が名前を持たないスクリプトの変数を読めること、そのとき loop ベンチの `--dump-code` が変わること（既定では変わらない）を確かめた。
- テスト: `tests/rb/binding_persist.rb`（新しい名前の層・eval との混在・`dup` / `clone`・キーワードの名前・`b.eval("yield")`・30 個の新しい名前と `GC.start`）、`proc_binding.rb`（捕まえた変数の読み書き、捕まえていない変数は `reg`、入れ子のブロック、eval の中で作った Proc、`Kernel#local_variables`、`&:sym`）、`toplevel_binding.rb`（参照の後で定義した変数、メソッドの中からの読み書きと eval、`return` でスクリプトが終わる）。`.expected` は CRuby master。3 本とも `GARUBY_GC_STRESS=1` で同じ出力。`tests/run.rs` の `errors` に `Proc#binding` と名前を持たないスクリプトの `TOPLEVEL_BINDING` の NotImplementedError を足した。
- 関門（この worktree の release、2026-12-06 JST、前 = `adfd835` の release を scratchpad で作ったもの）:
  - 警告 0（`cargo build --release`・`cargo test`）。`cargo test` 通る。
  - `--dump-code`: fib / tak / loop / gcd / empty とも前と同じ（diff 空）。
  - 命令数（`perf stat -e instructions:u`、各 -r 3、empty は -r 5、ばらつき 0.00 %）: fib 18,888,882,790 → 18,888,884,221、tak 60,931,431,444 → 60,931,433,091、loop 12,416,887,061 → 12,416,888,029、gcd 10,836,455,525 → 10,836,461,360（どれも +6K 以下、起動の差）。起動（empty.rb）16,780,239 → 16,783,058（+2.8K、+0.017 %。`Proc#binding` と `Kernel#local_variables` の定義）。
  - rubyharness（`JOBS=2`、PASS 行 前 → 後）: `CAT=binding` 61 → 90（FAIL 116 → 87）、`CAT=eval` 109 → 115（156 → 150）、`CAT=proc`（`Proc#binding` の範囲）133 → 156（856 → 833）、`CAT=toplevel` 74 → 74（変わらず。`TOPLEVEL_BINDING` を使うファイルは名前が `binding*` / `cov_*` などに散っているので下の数え直しで見た）。
  - 1.1 の数え直し（`tools/why.rb`、`JOBS=2`、2829 本、各 1 回。最後の 2 つの直し〔`Kernel#local_variables`、`TOPLEVEL_BINDING` の home〕の前の版）: ok 889 → 898（ok から落ちたもの 0）。止まりが変わったのは 19 本（うち 9 本が ok。ほかに差があるのはパニックのスレッド番号と行番号だけの 4 本）: `TOPLEVEL_BINDING` 8 本・private の `binding`（= `Proc#binding`）7 本・`b.eval("yield")` 2 本・`Binding#dup` 1 本・`local_variable_set` の新しい名前を eval から読む 1 本（binding.rb）が抜けた。その後の 2 つの直しで `eval_return_toplevel_binding_1107`・`proc_binding_in_eval_1025` も CRuby と同じ出力になった（全体は数え直していない）。抜けた先の止まり: `srand`（binding_cref_sdef_srand_seed）、`ruby2_keywords`（def_cref_and_binding）、`String#scrub`（cov_procar212）、prelude の `Method#to_proc` の eval の中の定数（`Method::D`、dm_super_escaped_proc）、トップレベルの eval の中の `private`（main_only_vis、下）、レジスタの変数（proc_binding_locals は問い 2 の (b)、binding_eval_backref_arity は `local_variable_set`）、入れ子の eval の `yield` が SyntaxError でなく LocalJumpError（gem_w19_eval_yield）。全体の上位は変わらず RationalNode 231、`Dir.tmpdir` の `File.expand_path` 89。
- 確かめていないこと / 残り: `make test` の全体と STRESS の全体（回していない）。トップレベルの eval の中の `private` / `public`（`eval("private; def x = 1")` も NameError。E2 から。main の `private` はコンパイラか呼び出しの側の特別扱いらしく、どこかは見ていない）。`Object.const_get(:TOPLEVEL_BINDING)` は最初の参照の前だと NameError（hook は `GetConstant`・`Object::`・`defined?` だけ）。`TOPLEVEL_BINDING.source_location` は CRuby が `["<main>", 0]`、garuby はスクリプトのパスと 0。Fiber の中で最初に参照したときは環境なし。レジスタの変数の文面は `Proc#binding` / `TOPLEVEL_BINDING` でも「call binding directly」で、合っていない。

### E5 cache と残り — 済み（eval-6、下の記録）

1. eval のコードの cache（3.5）。`100_000.times { eval("1") }` の RSS と時間を cache の前後で
2. eval の中の引数なし `super`（`sigs` から `method_params` を作る）
3. （範囲外にしたもの: `Binding#implicit_parameters`・`irb`・`source_location` の細部、`binding.of_caller` は CRuby にも無い）

**E5 の記録（eval-6、2026-12-06 JST、基準 `76bc086`）**: 入った。BASSAN の命令・`run`・`CFrame` / `invoke` / `FuncInfo` / 呼び出しの経路には触っていない。`unsafe` は 29 のまま。7 章の問い 4 は返事が無いので既定 (a)（cache だけ。違う文字列のコードは漏れたまま）。
- 作り（3.5 から変えた所と理由）:
  - cache は `Vm::eval_cache`（キー `binding::EvalKey` =（ソースのバイト列, ファイル名, 行, Binding の `func`, 最上位が前から持つ名前〔`local_variable_set` の層〕）→（unit, 環境の大きさ））。`binding.rs` の `compile_in` の入口で引き、コンパイルに成功したときだけ入れる（SyntaxError・レジスタの変数の NotImplementedError は入れない。毎回同じ例外を出し直す）。
  - 3.5 の「種類（eval / module_eval / instance_eval）」はキーに入れなかった。コンパイルの結果は種類に依らない（cref・self・定義先は走らせるときの `BlockRef` と `string_eval_scope` で決まり、コードには入らない）。`dyn_levels` は E2 / E4 で作らなかったので、その役は `func`（層 = eval の最上位の関数の `ScopeInfo`、静的）と `own` がする。label の材料の `d.method` はレジスタの変数のエラー文にしか使わないので、成功したコードのキーには要らない。
  - 使い回してよい理由（docs/gc.md）: コレクタは動かす（moving）ので、コードはもともとヒープの値を持たない（文字列リテラルは `vm.strings` の番号で、走るたびに新しい String を作る。定数・メソッドは site の inline cache で、serial で確かめる）。`tests/rb/eval_cache.rb` で、文字列を書き換えた後の再実行・2 つのメソッド / ブロック / Binding で同じ文字列・`__FILE__` / `__LINE__`・間でのメソッドの再定義と定数の定義・`class_eval` / `instance_eval` を別の受け手で・SyntaxError の繰り返し・2000 回 + `GC.start` を CRuby と比べた（`GARUBY_GC_STRESS=1` でも同じ）。
  - ついでに `Vm::scope_info` を `units` の後ろからの線形探索から二分探索にした（eval が unit を足すたびに、スクリプトの関数の探索が長くなっていた。違う文字列が続くときの時間の大半）。
  - ついでに直したもの（E5 の照合で見つけた、CRuby と違った所）: (1) `Binding#eval` / `eval(s, b)` の既定のファイル名は Binding の場所でなく **eval を呼んだ場所**（CRuby の eval_default_path。前は `(eval at` + Binding を作った行）。(2) 引数なし `super` の `**rest` 付きの Hash の順は CRuby と同じく `**rest` が先（`rest.merge(キーワード)`。eval の外も同じコード）。(3) メソッドの外の `super` は `NoMethodError: super called outside of method`（前は RuntimeError。define_method の方は RuntimeError のまま、CRuby と同じ）。
- 引数なし `super`: `ScopeInfo::zsuper`（`def` の関数だけ、引数の名前と種類、`&b` を除く。prelude は作らない）を足した。eval のコンパイルは Binding の層の一番外（メソッド）の `zsuper` を eval の parse の定数に引き直して `method_params` に入れ、あとは eval の外と同じ `ForwardingSuperNode` の道。メソッドの外（トップレベル・クラス本体）は `__zsuper_outside`。引数がレジスタにある（`send(:eval, "super")`）ときは 2.4 の NotImplementedError（`zsuper_loc`）。分割代入の引数（`def m((a, b))`）は未対応のまま（eval の外も同じ）。
- 匿名の `*` / `**` / `&` / `...` の転送（E2 の残り）: `ScopeInfo::locals` に `*` / `**`（隠しの局所変数 `ANON_REST` / `ANON_KWREST`）と `&`（局所変数でない、prism の印だけ）を CRuby の局所変数の表と同じ名前で載せ、`compile_in` が prism の scope に `__fwd_rest` / `__fwd_kw` / `__fwd_blk`（`prism_opts.rs` の転送の印）として渡す。印の付いた関数（2.3）では隠しの `*` / `**` も環境に置く（ベンチは印が無いので変わらない）。`local_variables` は `*` / `**` / `&` を出さない。匿名の引数を持つメソッドの eval の引数なし `super` もこれで動く。
- レジスタの変数の Binding の文面（E4 の残り）: `Proc#binding` / `TOPLEVEL_BINDING` / `send(:binding)` のどれにも合うように、括弧の中を「binding / eval を直接呼ぶ関数だけが全部の局所変数を Binding から見える所に置く（`send(:binding)`・それを使わないブロックの `Proc#binding`・名前を持たないスクリプトの `TOPLEVEL_BINDING` は違う）」にした（前は「call binding directly」だけ）。
- 測ったもの（この worktree の release、前 = `76bc086` の release。`/usr/bin/time`、1 回ずつ、開発機）:

  | プログラム | 前 | 後 | CRuby master |
  |---|---|---|---|
  | `100_000.times { eval("1") }` | 68.09 s / 197,548 KB | 0.11 s / 14,852 KB | 0.56 s / 24,068 KB |
  | `100_000.times { \|i\| binding.local_variable_set(:zz, i) }`（毎回新しい Binding に新しい名前） | 120.84 s / 212,852 KB | 0.16 s / 14,148 KB | 0.45 s / 24,620 KB |
  | `20_000.times { \|i\| eval("#{i}") }`（違う文字列、cache が効かない） | 2.05 s / 50,900 KB | 0.34 s / 57,852 KB | （測っていない） |

  前の 68 s の大半は時間が eval の回数の 2 乗で伸びる `scope_info` の線形探索。違う文字列では漏れは残り（1 回あたり約 2.5 KB、cache のキーの分だけ前より増える）、時間は二分探索で減った。
- テスト: `tests/rb/eval_cache.rb`、`tests/rb/eval_zsuper.rb`（位置・省略可能・`*rest`・後置・キーワード・`**kw`・ブロックを渡す・書き換えた引数・ブロックの中・入れ子の eval・`binding.eval("super")`・メソッドの外・fileutils の形の `module_eval` の `super`・匿名の `*` / `**` / `&` / `...` の転送と `local_variables`・`send(:eval, "super")` のレジスタの引数は「CRuby の値か NotImplementedError」）。`.expected` は CRuby master。両方 `GARUBY_GC_STRESS=1` で同じ出力。
- 関門（この worktree の release、2026-12-06 JST、前 = `76bc086` の release を scratchpad で作ったもの）:
  - 警告 0（`cargo build --release`・`cargo test`）。`cargo test` 通る（10 本、175 秒）。
  - `--dump-code`: fib / tak / loop / gcd / empty とも前と同じ（diff 空）。
  - 命令数（`perf stat -e instructions:u`、各 -r 3、empty は -r 5、ばらつき 0.00 %）: fib 18,888,901,852 → 18,888,904,882、tak 60,931,460,665 → 60,931,463,039、loop 12,416,906,325 → 12,416,909,382、gcd 10,836,482,111 → 10,836,485,504（どれも +3.4K 以下、起動の差）。起動（empty.rb）16,795,934 → 16,799,392（+3.5K、+0.02 %。足したのは空の HashMap 1 つ・`ScopeInfo` の 1 項・二分探索で、差の中身は確かめていない）。
  - rubyharness（`JOBS=2`、PASS 行 前 → 後）: `CAT=eval` 115 → 148（FAIL 150 → 117）、`CAT=binding` 90 → 92（87 → 85）、`CAT=super` 209 → 210（104 → 103）。新しく落ちたファイルは無い（FAIL の行が変わった 2 本 `eval_super_1124b`・`super_case_misc_1124l` は前も落ちていて、落ちる行が減った）。
  - `unsafe` 29 → 29。
  - 1.1 の数え直し（`tools/why.rb`、`JOBS=2`、t/hand と t/syntax の 2841 本、前後とも 1 回）: ok 920 → 925（ok から落ちたもの 0）。止まりが変わったのは 13 本: ok になった 4 本（`eval_anon_forwarding`、`eval_super_1124b`・`eval_zsuper_1019`・`return_semantics_1016` は eval の中の引数なし `super`）、パニックのスレッド番号と行番号だけ 4 本、eval のファイル名が呼び出しの場所になっただけ 3 本（`dm_super_escaped_proc`・`eval_method_name`・`main_only_vis`）、文面が変わっただけ 1 本（`binding_eval_backref_arity`）、`for_loop_preempt_1120` が exit 124（単独で走らせると前後とも同じ `report_on_exception=` の NoMethodError で 1 秒以内に終わる。数え直しのときの負荷のため）。全体の上位は変わらず RationalNode 231。

**eval の全体で残っているもの（E5 の後）**: (1) 違う文字列の eval のコードは漏れる（問い 4 の (a)。コードの GC は require.md 8.2、`Vm::eval_cache` もそれと一緒に消す形にする）。(2) 別の道（`send(:eval)`・alias・`method(:eval)`）で来た eval・`Proc#binding`・`TOPLEVEL_BINDING` がレジスタの変数に触れると NotImplementedError（問い 1〜3 の既定）。(3) トップレベルの `private` / `public`（eval の外でも NameError: main の特異メソッドの `public` / `private` が無い。eval の問題ではないので todo の別の項にした）。(4) 入れ子の eval の `yield` が SyntaxError でなく LocalJumpError、prelude の `Method#to_proc` の eval の中の定数、`Object.const_get(:TOPLEVEL_BINDING)`、`TOPLEVEL_BINDING.source_location`（E4 の残り、todo）。(5) eval の中の `__ENCODING__`（コンパイラ全体で未対応）。(6) 分割代入の引数を持つメソッドの eval の引数なし `super`。(7) 範囲外: `Binding#implicit_parameters`・`irb`。

## 9. 兄弟の実装

- **saruby**（`~/ruby/astrust/sample/saruby/src/builtins/binding.rs`・`compile.rs`）: 同じ「名前で印 → 全部を環境」（`eval`・`binding`・`local_variables`・文字列の `*_eval`）。`RBinding { self_, env, names: Vec<Vec<(Sym, hops, idx)>>, cref, me, file, line, blk, … }`、iseq ごとの `local_names`（環境の添字か -1）と `parent` から名前の層を作る（3.1 とほぼ同じ）。**印の無いフレームでは環境にない変数を名前の層に入れない**ので、`send(:eval, "x")` は `x` をメソッド呼び出しとして NameError にする（2.4 で garuby は採らない形）。`TOPLEVEL_BINDING` は主のスクリプトが名前を持たないとき空の環境で作る
- **koruby**（`~/ruby/astro/sample/koruby`）: 読んでいない（時間の都合で saruby だけ見た）

## 10. 確かめたこと / 確かめていないこと

確かめた:
- 1.2 の数（この worktree の release、`tools/why.rb`、2026-12-06 JST、1 回）
- 4 章の CRuby master の振る舞い（scratchpad の `oracle.rb` / `oracle2.rb`、1 回ずつ）
- コード: 局所変数の置き場（`compile.rs` の `function` / `captured` / `var_in`）、レジスタ = SSA の値の番号（`code.rs` の冒頭）、ブロックの外の環境の slot（`vm.rs` の `invoke_block`）、`yield_under`、prism の `scopes` の option（`prism_opts.rs`）、いまの `binding`（`binding.rs`）

確かめていない（実装の段で）:
- 5 章の「命令数が変わらない」「起動 +数 K 以内」は見込み。E1 で測る
- prism の `scopes` で、匿名の `*` / `**` / `&` / `...` を含む外のスコープの扱い（転送の印の渡し方）
- eval の中の `Fiber.yield`（4.5）、eval の label の作り方（`block_level` を写すだけで CRuby と同じ文字列になるか）
- ~~`instance_eval` の文字列で `Module.nesting` が `[Foo]` になる理由~~ → E3 で `StringScope::nest`（受け手のクラス）を見せる形にした（8 章の E3 の記録）
- koruby の作り
