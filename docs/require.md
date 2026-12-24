# `require` / `require_relative` を実行時に読んでコンパイルする作り（設計）

todo「`require` / `require_relative` を実行時に読んでコンパイルする作り」、docs/optcarrot.md 5 節。**実装済み**（`$LOAD_PATH`・`-I`・`-r`・標準ライブラリの読み込みも。C 拡張は garuby 用に build した `x.garuby.so` だけを読む: docs/cext.md 6、cext-1）。この文書は実装の前に書いた設計で、「まだ無い」「これから」はその時点のもの。

- 書いた日: 2026-11-27（JST）。garuby: commit `5e757fc`
- 照合先: `~/ruby/install/master/bin/ruby`（`ruby 4.1.0dev (2026-11-25T20:48:00Z HEAD 4282b7110c)`）、二番目 `~/ruby/install/ruby_4_0/bin/ruby`（`ruby 4.0.10`）
- 目標: Optcarrot の `bin/optcarrot` を、ファイルをまとめずに（`require_relative "../lib/optcarrot"` から）動かす

## 0. 要約（決める点ごとの推奨）

| # | 決める点 | 推奨 |
|---|---|---|
| 1 | Program の形 | **ファイルごとの「単位」（`Unit`）を `Box::leak` して `&'p Unit` にし、`Vm` は全単位をつないだ表（`codes: Vec<&'p Code>`、`sites`・`class_defs`・`strings` は `Vm` が持つ `Vec` に追記）を持つ。** ID（`FuncId`・site・class_def・string）はコンパイラが続き番号で振る大域の番号。`Vm<'p>` の寿命は作り替えない。`unsafe` は増えない |
| 2 | コンパイラの状態 | `Compiler<'a>` を「ファイルをまたいで持ち越す番号」（`CompileState`: 次の FuncId・`ncaches`・文字列の数・class_def の数・`opt`）と「1 ファイルの間だけのもの」（`pr`・`envs`・`method_params`・`pre_targets`・`redo_in_file`）に分ける。`compile` を `compile_unit(&mut CompileState, &ParseResult, file) -> Unit` にし、prelude・スクリプト・require したファイルが同じ関数を通る |
| 3 | 意味論 | CRuby と同じに（3 章の表は master と 4.0.10 で確かめた。両者で差は無かった）。`$LOADED_FEATURES` は本物の Array（`$"` と同じオブジェクト）、`$LOAD_PATH` は空の Array で始め `-I` を入れる。`.rb` だけ補完、`.so` と見つからないものは `LoadError`。標準ライブラリは **「CRuby で最初から読まれている feature（`set` など）だけ false、ほかは LoadError」** |
| 4 | 呼び出しの経路 | `Kernel#require` は Rust の builtin。読み込んだ単位のトップレベルを `ENTRY` のフレームとして入れ子の `run` で走らせる（`invoke_block` と同じ道）。`run_main` の 1 ファイル分の処理を `run_toplevel` に切り出して共有する。ホットな経路は表の引き方が `prog.codes[id]` → `self.codes[id]` に変わるだけで、試作で fib / tak / gcd は −0.2〜−0.3 %、while は差なし（4 章） |
| 5 | 起動の費用 | require の作りは prelude の事前コンパイルを要しない。ただし「単位」を作ることで、prelude を build 時にコンパイルして埋め込む道（別の段、未実装）の受け皿になる。空のスクリプト 16.5M 命令のうち、prelude の parse が約 5.1M、コンパイルが約 7.4M、AST の drop が約 0.7M（5 章） |
| 6 | 段の分け方 | 4 段（6 章）: (1) 単位と大域の表（挙動を変えない）、(2) `require` / `require_relative` と `$LOADED_FEATURES` / `$LOAD_PATH`、(3) エラーと backtrace（LoadError・SyntaxError・`<top (required)>`・循環）、(4) `load` と `-I`、Optcarrot |
| 7 | 兄弟 | saruby は同じく「実行時にコンパイルして `&'static` に leak」（7 章）。koruby は AST を読んで評価するだけで、`$LOADED_FEATURES` は無い |

user に決めてもらう点は 8 章。

## 1. Program の形

### 1.1 いまの形

- `compile::compile(prelude, script, file, opt)` が 1 つの `Program`（`funcs`・`mains`・`files`・`infos`・`codes`・`sites`・`class_defs`・`strings`・`sigs`）を作る。prelude とスクリプトの 2 つの構文木をまとめてコンパイルし、`lower` が `Tables`（`sites` は `ncaches` の数だけ、`class_defs` は `lower` の中で push）を埋める。
- `Vm<'p>` は `prog: &'p Program` を持つ。`run_body` と `slow_op` の先頭で `let prog = self.prog;` と参照を局所変数に写し、`ops: &[Op]` を `self` の借用と切り離して持つ（`&mut self` のメソッドを呼びながら `ops` を読める）。**この形が「Program を伸ばせない」理由の中心**: `Program` を `Vm` が持って可変にすると、`ops` は `self` からの借用になり、`&mut self` の呼び出しと共存できない。
- `Program` を引く場所（`grep`）: `prog.codes[…]` が vm.rs に 10 か所と proc.rs に 1 か所、`prog.sites`（`slow_op`・`send_miss`）、`prog.funcs[id].pool`（`slow_op`）、`prog.class_defs`、`prog.strings`、`prog.infos`（proc.rs）、`prog.sigs` / `prog.files`（method.rs、backtrace）、`prog.mains`（`run_main`）。
- `Program` はヒープの値を持たない（`Op::Lit` に入るのは Fixnum・flonum・nil / true / false・Symbol・`V::class(ClassId)` の即値だけ。文字列は `NewString` が表の添字から実行時に作る）。だから **Program がどう伸びても GC の root は変わらない**。

### 1.2 案

| 案 | 中身 | 代償 |
|---|---|---|
| A. `Vm` が `Program` を持って可変にする（`Vec::push`） | 1 つの表を伸ばす | `ops` を `self` から切り離せない。切り離すには `ops` を `Rc<[Op]>` にして `reload!` ごとに参照数を増減する（呼び出し・戻りのたびに数命令と分岐）か、生ポインタ（`unsafe`、インタプリタの中核に置くことになる）。`Vm<'p>` の寿命も外れて、`Fibers<'p>` などの作り替えが要る |
| B. 毎回の require で「前の全部 + 新しいファイル」の `Program` を作り直し、`self.prog` を差し替える | 借用はいまのまま | 外側の `run_body` の `prog` は古いまま（新しい FuncId を引くと範囲外）。`reload!` で毎回 `self.prog` を読み直せば済むが、`Code` を写すので require の回数 × 全コードの大きさの仕事とメモリ（古いものは捨てられない: 走っているフレームが指す） |
| **C. ファイルごとの単位を leak し、`Vm` が単位をまたぐ表を持つ（推奨）** | `compile_unit` が作った `Unit` を `Box::leak` して `&'static Unit`（`&'p` に縮む）。`Vm` は `codes: Vec<&'p Code>`（FuncId で引く）を持ち、require のたびに push する。`sites`（`SendSite` は `Copy`）・`class_defs`（`Copy`）・`strings` は `Vm` の `Vec` に追記する。`caches` は `sites` の数まで `resize` | 1 段の間接（`self.codes[id]` が参照を読み、その先の `Code` を読む）。試作で命令数はむしろ減った（1.4）。読み込んだコードはプロセスの終わりまで解放しない（CRuby でも require したファイルのメソッドは残る。1.6）|
| D. 単位の列を持ち、ID を（単位, 添字）にする | 大域の番号を振らない | `Op` の中の ID が 2 つ組になる（`Site` は 3 バイト）か、フレームが単位を持って毎回引き直す。呼び出しのたびに単位の表を引く分が増える。C より重く、得るものが無い |
| E. arena（`typed_arena` など）に単位を置き、`Vm<'p>` が `&'p Arena` を借りる | C の leak の代わりに、main の終わりで解放する | 依存の crate が増える（中身は `unsafe`）。終わりに解放する仕事が増えるだけで、利点は「leak でない」ことだけ（いまも終わりに `Program` と AST の drop で約 1.3M 命令使っている: 5 章） |

### 1.3 推奨（C）の詳細

```rust
/// 1 つのファイル（prelude、スクリプト、require したファイル）をコンパイルしたもの。番号は大域。
pub struct Unit {
    pub file: u32,                      // Vm::files の添字
    pub main: FuncId,                   // トップレベル
    pub first_func: u32,                // この単位の FuncId は first_func..first_func + codes.len()
    pub codes: Vec<Code>,               // pool は Code に移す（下）
    pub infos: Vec<FuncInfo>,
    pub sites: Vec<SendSite>,           // site 番号 first_site.. の分
    pub class_defs: Vec<ClassDef>,
    pub strings: Vec<Vec<u8>>,
    pub sigs: HashMap<u32, (String, u32)>,
    pub funcs: Vec<Func<Insn>>,         // --dump / --dump-code のためだけ（走らせるときは読まない）
}
```

- `Vm` が持つもの: `codes: Vec<&'p Code>`、`infos: Vec<FuncInfo>`（`Copy`、写す）、`sites: Vec<SendSite>`、`class_defs: Vec<ClassDef>`、`strings: Vec<&'p [u8]>`、`sigs`（`HashMap` に足す）、`files: Vec<String>`、`units: Vec<&'p Unit>`。`Vm::new` は prelude とスクリプトの単位を、require は読んだ単位を `add_unit(&'p Unit)` で足す。
- `slow_op` の `prog.funcs[id].pool`: 走らせるのに要るのは `pool`（引数の列）だけなので、`lower` で `Code` に写す。`Code` を 128 バイトに保つ理由（code.rs のコメント「大きいと `codes` を引くのに 1 命令増える」）は、表が `&Code`（8 バイト）の列になれば無くなる。
- `run_body` / `slow_op` の `let prog = self.prog;` は消え、`let code = self.codes[id.0 as usize];`（`&'p Code` を写すので、`self` の借用はその場で終わる）。`ops: &'p [Op]` はいまと同じく `self` と切り離される。
- inline cache: `caches` は site 番号で引くまま。新しい単位の site は番号が続くので、`caches.resize(sites.len(), empty)` だけ。**新しいファイルの `def` は、いまと同じく `serial` を上げて全部の cache を無効にする**（require で特別なことはしない）。
- `redefined`: 演算子の再定義の追跡はメソッド表の側（`define_method` → `update_redefined`）なので、どのファイルで `def Integer#+` しても同じ。変更は要らない。
- `Site` は 3 バイト（2^24 個まで）。Optcarrot 全体でも桁が足りる（prelude で数千）。超えたら `assert!` で止まるのはいまと同じ。
- `FuncId` は `u32` の続き番号。`Unit::first_func` は `--dump` と検査のためだけ。
- `--dump` / `--dump-code`: いまは「スクリプトの関数だけ」（`info.file == SCRIPT`）を出す。require したファイルは実行しないとコンパイルされないので、**`--dump` / `--dump-code` は最初のスクリプトの分だけを出し、require は実行しない（いまと同じ）**。require 先を見たいときは、そのファイルを直接 `--dump` する。実行しながら読んだ単位を出す `GARUBY_DUMP_REQUIRED=1`（stderr に単位ごと）は、要るとわかってから足す。

### 1.4 間接の費用（試作で測った）

`Vm` に `codes: Vec<&'p Code>` を足し、vm.rs の `prog.codes[…]` 10 か所と proc.rs の 1 か所を `self.codes[…]` にしただけの試作（scratch で `5e757fc` から。sites・pool はそのまま `prog` から）。release、開発機、`perf stat -e instructions:u`、各 3 回（最小〜最大）:

| bench | 5e757fc | 試作（`Vec<&Code>`） | 差 |
|---|---:|---:|---:|
| 空のスクリプト | 16,544,842〜16,550,546 | 16,557,693〜16,562,665 | +約 1.3 万（起動時に表を作る分） |
| fib | 15,198,062,985〜070,230 | 15,153,044,220〜081,800 | −0.30 % |
| while | 12,866,631,681〜634,241 | 12,866,640,073〜644,120 | +約 1 万（起動の分だけ） |
| tak | 29,935,175,106〜183,405 | 29,843,586,338〜594,527 | −0.31 % |
| gcd | 27,948,768,500〜783,213 | 27,884,482,252〜490,489 | −0.23 % |

- 呼び出しの無い while は起動の分しか変わらない（効果が原理的に出ない構成で差が出ないこと = 計測の確かめ）。呼び出しの多い fib / tak / gcd は減った。**減った理由は確かめていない**: 見込みは「128 バイトの `Code` の添字計算（シフトと加算）が、8 バイトの列ではアドレス指定 1 つに入る」ことで、間接の 1 load と相殺以上になる。コード配置の変化の可能性も残る（逆アセンブルしていない）。fib で 1 呼び出しあたり約 2 命令減の計算（fib(24) × 150 ≒ 2,250 万呼び出し、差 4,500 万命令）。
- 時間は測っていない（開発機では命令数だけ）。試作は commit していない（scratch で作って消した）。

### 1.5 `Vm<'p>` の寿命

C なら作り替えは要らない。`Box::leak` した `&'static Unit` は `&'p Unit` に縮むので、`Vm<'p>`・`Fibers<'p>` はそのまま。main の `prog` も単位にして leak するか、いままでどおり main の局所に持つかは実装の段で決めてよい（どちらでも型は通る）。leak にすると終わりの drop（約 0.5M 命令、5 章）も消える。

### 1.6 leak について

- 読み込んだコードは、メソッド・ブロック・Proc が指し続けるので、もともと終わりまで解放できない（CRuby の iseq は GC されうるが、require したファイルのメソッドの iseq は残る）。leak で失うのは「終わりに解放すること」だけ。
- `load` で同じファイルを何度も読むと、そのたびに単位が増えて解放されない。Optcarrot では `load` を使わない。ループで `load` するプログラムでは漏れる（todo に書く）。
- `Box::leak` は safe（`unsafe` は増えない）。`grep -rn unsafe crates/*/src` の数は変わらない。

## 2. コンパイラの状態

いまの `Compiler<'a>` のフィールドを、持ち越すものと 1 ファイルだけのものに分ける:

| フィールド | 持ち越す | 理由 |
|---|---|---|
| `funcs`（作った関数の列） | 番号だけ持ち越す（`next_func`）。関数自体は単位ごとに `Unit` へ出す | FuncId は大域 |
| `ncaches` | 持ち越す（`next_site`） | site 番号は大域。`lower` の `Tables::sites` は `next_site` から始まる範囲を埋める |
| `strings` | 番号だけ持ち越す（`next_string`） | `NewString` の添字は大域 |
| class_defs（`lower` の `Tables::class_defs`） | 番号を持ち越す（`next_class_def`）。`lower` が `Tables` の始まりの番号を受け取る | `DefineClass` の添字は大域 |
| `sigs` | 単位ごと（FuncId が大域なので鍵は衝突しない） | |
| `opt` | 持ち越す（全ファイルで同じ） | `--no-opt` は require したファイルにも効く |
| `pr`・`file` | 1 ファイルだけ | |
| `envs`・`method_params`・`pre_targets` | 1 ファイルだけ（トップレベルのコンパイルの終わりに空になっている。空でなければ panic で検査） | トップレベルのローカル変数はファイルごと（CRuby と同じ: 3 章の表、`a.rb` の `a_local` は呼んだ側から見えず、呼んだ側の `x` も見えない） |
| `redo_in_file` | 1 ファイルだけ | いまも prelude では探していない。require したファイルでは探す |

- 新しい入口: `pub fn compile_unit(st: &mut CompileState, pr: &ParseResult, file: u32, label: &str) -> Result<Unit, CompileError>`。`label` は `<main>`（スクリプト）か `<top (required)>`（require / load。backtrace の段の名前、3 章）。prelude は `<main>` のまま（prelude の段は backtrace に出さない扱いを別に持つ: docs/frames.md 5 章）。
- `compile` は `compile_unit` を 2 回呼ぶ薄い包みとして残す（`cargo test` の呼び出し元を変えないため）か、呼び出し元ごと直す。
- `CompileState` は `Vm` が持つ（require が使う）。`Compiler<'a>` は `compile_unit` の中だけの局所の値になり、`'a` は 1 ファイルの構文木の寿命。構文木は単位を作ったら drop してよい（`Code` は構文木を指さない）。
- `self` は main、cref は Object（`Definee::Object`、cref 0）。いまのスクリプトのトップレベルと同じ扱いで、コンパイラ側の変更は無い。トップレベルの `def` が private なのは実行時（`default_visibility`、4 章）。

## 3. 意味論（CRuby と同じに）

### 3.1 CRuby で確かめたこと

scratch のテスト（`main.rb` と `sub/` の 8 ファイル）を master と 4.0.10 で流した。**2 つの出力は同じだった**（diff なし）。

| 項目 | CRuby（master = 4.0.10） |
|---|---|
| 1 回目の `require_relative "sub/a"` | `true`。`a.rb` の中で `self` は `main`、`Module.nesting` は `[]`、呼んだ側のローカル `x` は `defined?` で nil |
| 2 回目（`"sub/a"`・`"sub/a.rb"`・絶対パスの `require`） | どれも `false` |
| 呼んだ側から `a.rb` のローカル変数 | 見えない（`defined?(a_local)` が nil） |
| `$LOADED_FEATURES` | 絶対パス（`…/sub/a.rb`、拡張子つき）。`$"` と同じオブジェクト。`$:` と `$LOAD_PATH` も同じオブジェクトの Array |
| `require_relative` の基準 | 呼んだコードのファイルの場所（メソッドの中で呼んでも、そのメソッドを書いたファイル）。CRuby は symlink を解いた実パス |
| `require "x"`（相対で `$LOAD_PATH` に無い） | `LoadError`: `cannot load such file -- x`、`e.path` は `"x"`。カレントディレクトリは探さない（`./x` なら探す） |
| `require_relative` で無いファイル | `cannot load such file -- /abs/dir/sub/nonexistent`（絶対パス） |
| `.so` を指定 / 拡張子なしで `.so` だけ | `LoadError`（garuby は拡張を読めないので常に。文面は上と同じ形） |
| 読み込み中の例外 | そのまま呼んだ側に伝わる。feature は `$LOADED_FEATURES` に**入らない**（もう一度 require すれば読み直す） |
| 例外の backtrace | `…/sub/raises.rb:2:in 'Object#rr'`、`…/sub/raises.rb:3:in '<top (required)>'`、`main.rb:23:in 'Kernel#require_relative'`、`main.rb:23:in '<main>'` |
| 構文エラーのファイル | `SyntaxError`（`ScriptError` の子。`rescue => e` では捕まらない）、メッセージの先頭 `…/syntax_err.rb:2: syntax errors found`。feature は入らない。それより前の文も実行されない（ファイル全体を先に parse する） |
| 循環 require（c1 → c2 → c1） | 内側の `require_relative "c1"` は `false`（読み込み中のものは読み込み済みとして扱う）。warning は `-w` のときだけ: `…/c2.rb:2: warning: …/c2.rb:2: warning: loading in progress, circular require considered harmful - …/c1.rb` と、`\tfrom …:in  '…'`（`in` の後に空白 2 つ）の行 |
| トップレベルの `return` | そのファイルの残りを飛ばし、`require` は `true` |
| トップレベルの `def` | private（`Object.new.d_def` は `private method 'd_def' called for an instance of Object`） |
| `require 1` | `TypeError: no implicit conversion of Integer into String` |
| `require` / `require_relative` | `Kernel` の private メソッド |
| `load "sub/loaded.rb"` | 毎回実行して `true`。`$LOADED_FEATURES` に入らない。相対パスは `$LOAD_PATH` → カレントディレクトリの順に探す |
| `require "set"` | `false`（`set.rb` が最初から `$LOADED_FEATURES` にある）。`--disable-gems` でも最初からあるのは `enumerator.so monitor.so thread.rb fiber.so rational.so complex.so pathname.so ruby2_keywords.rb set.rb encdb.so transdb.so wait.rb wait.so` |
| `require "stackprof"`（無い gem） | `LoadError: cannot load such file -- stackprof` |
| 捕まえない LoadError の表示 | `main.rb:37:in 'Kernel#require_relative': cannot load such file -- /abs/… (LoadError)` と `\tfrom main.rb:37:in '<main>'` |

（確かめていない: symlink、スレッドから同時に require した時の待ち、`$LOADED_FEATURES` を Ruby の側で書き換えた時、`require` の引数の `to_path`。）

### 3.2 garuby での作り

- **`$LOADED_FEATURES` / `$"`**: 起動時に Array を 1 つ作り、2 つの名前で同じ値を置く（globals は root なので GC はそのまま）。中身は 3.1 の「最初からある feature」のうち `set.rb` など garuby が名前だけ持つもの（8 章の質問）。重複の判定は `$LOADED_FEATURES` の Array を読む（CRuby と同じく、Ruby から書き換えれば効く）。高速化の索引（CRuby の `loaded_features_index`）は、遅いとわかってから。
- **読み込み中の表**: `Vm::loading: Vec<String>`（絶対パス）。2 度目の require（循環）は `false`。`-w` は garuby に無いので warning は出さない（`$VERBOSE` を入れる時に足す）。
- **`$LOAD_PATH` / `$:`**: 空の Array で始める（CRuby の標準ライブラリのディレクトリは入れない: 3.3）。`-I dir` を main.rs で受けて先頭に入れる（CRuby と同じく複数可）。探すのは、絶対パス・`./`・`../` で始まる名前はそのまま、ほかは `$LOAD_PATH` の各要素の下。
- **拡張子**: 名前が `.rb` で終わればそのまま、拡張子なしなら `.rb` を付けて探す。`.so` / `.o` / `.dll` などで終わるものは探さずに LoadError（文面は 3.1 と同じ）。
- **feature の名前**: 見つかったファイルを `std::fs::canonicalize`（symlink を解いた絶対パス）。`__FILE__` は CRuby と同じく「見つけたパス」（require_relative なら絶対パス）で、prism の `filepath` に渡す（`SourceFileNode` はいまそれを文字列にしている）。
- **`require_relative` の基準**: 呼んだ Ruby のフレーム（`BUILTIN` でない一番上）の `Code::file` → `files[…]`。`-e` のときは CRuby と同じくカレントディレクトリ。prelude の中から呼ぶことは無い（呼んだら LoadError でよい）。
- **`__dir__`**: いま無い。`require_relative` と同じ「呼んだフレームのファイル」の dirname を返す builtin として同じ段で足す（Optcarrot は使わないが、`__FILE__` と並ぶ最小限）。
- **例外**: 読み込みの途中の例外は Err のまま返す（`loading` から外し、feature は足さない）。成功したら feature を足して `true`。CRuby と同じく「足すのは実行の後」。
- **構文エラー**: parse の誤りは `SyntaxError`（いま無ければ `ScriptError < Exception`、`SyntaxError < ScriptError`、`LoadError < ScriptError` を足す）。メッセージは `file:line: syntax errors found` の 1 行目までを合わせ、その後の prism の詳しい表示は合わせない（rubyharness はテストの出力の比較で、捕まえない SyntaxError の表示までは見ていない見込み: 確かめていない）。
- **未対応の構文**（garuby の `CompileError`）: いまは起動時に `file:line: not supported yet: …` で終わる。require したファイルでは、**その時点で同じ文面を出して終了（exit 1）**にする（例外にすると、`rescue LoadError` している Optcarrot の driver 選択などが黙って別の道を通り、未対応が見えなくなる）。8 章の質問 4。
- **backtrace の段の名前**: require したファイルのトップレベルは `<top (required)>`（`compile_unit` の `label`）。builtin の段は `Kernel#require_relative`（いまの builtin の段の表示 `method_label` のまま出る見込み）。

### 3.3 標準ライブラリ

Optcarrot が既定の起動（`--benchmark`、headless）で読むのは自分の `lib/` だけ（`grep` の結果: `bin/optcarrot` → `lib/optcarrot.rb` → `optcarrot/*.rb` 9 つ、`cpu.rb` / `ppu.rb` → `opt.rb`、`rom.rb` のクラス本体の中で `mapper/*.rb` 4 つ）。`require "zlib"`（zip の ROM）・`"stackprof"`（`--stackprof`）・`"ffi"` / `"io/console"`（SDL などの driver）はメソッドの中の条件つきで、既定では通らない。`driver.rb:43` の `require_relative "driver/#{name}_#{type}"` は `:none` では呼ばれず、自動選択のときは `rescue LoadError` で次を試す。

rubyharness（`~/ruby/rubyharness/t`、2,388 ファイル）: `require` の行があるのは 505 ファイル、`require_relative` は 1、`load` は 16。garuby がいま最初に `undefined method require` で止まるのは 159（why.tsv）。その 159 が最初に require するもの: `tmpdir` 39、`rbconfig` 16、`stringio` 14、`socket` 13、`set` 11、`ripper` 11、`date` 7、`bigdecimal` 7、`json` 5、`zlib` 5 ほか。どれも garuby に無い標準ライブラリ。

| 案 | 中身 | 代償 |
|---|---|---|
| **a. 最初から読まれている feature（`set` など）は `false`、ほかは LoadError（推奨）** | CRuby で既に読まれているものを `require` しても何も起きないのは CRuby と同じ。無いものは無いと言う | rubyharness の 159 は先へ進まない（止まる理由が `LoadError` に変わるだけ。`set` の 11 は先へ進み、`Set` が無いことで止まる） |
| b. 知らないものは全部 `false`（koruby 式） | 先へ進むテストが増え、why.rb の次の理由が見える | CRuby と違う（無いライブラリが「読み込み済み」に見える）。`rescue LoadError` で別の道を選ぶプログラムを誤らせる（Optcarrot の driver 選択がそう） |
| c. CRuby の pure-Ruby の標準ライブラリ（`rubylibdir` の `.rb`）を読む（saruby 式） | `tmpdir`・`set` などを本物のソースで動かす | garuby の構文と builtin の対応がまだ小さく、ほとんどのファイルが未対応の構文で止まる。builtin を増やさない方針（CLAUDE.md）とも合わない。照合先の版にも依存する |

推奨は a。b は「why.rb で止まる理由を見るためだけの切り替え（環境変数）」として入れる余地はあるが、今回の段には入れない。

## 4. 呼び出しの経路

- `require` / `require_relative` / `load` は `Kernel` の private な builtin（Rust）。中身: 名前の解決 → 読み込み済みの判定 → ファイルを読む → parse → `compile_unit` → `Box::leak` → `add_unit` → トップレベルを走らせる → feature を足す。
- **トップレベルの走らせ方**: いまの `run_main` の 1 ファイル分（レジスタの用意、`self = main`、`default_visibility` に private を積む、`Frame { flags: ENTRY | IS_HOME, cref: 0, method: (NO_CLASS, …) }` を積んで `run`）を `run_toplevel(func, base)` に切り出し、`run_main`（`base = 0`）と require（`base = a.top()`: builtin の引数の上）が使う。
  - `default_visibility` の後始末: `run_main` は `clear()` しているが、入れ子では「自分が積んだ項目だけ」を外す（クラス本体の終わりと同じ規則: docs/frames.md 8.7。積んだ時の serial と Fiber で選ぶ）。
  - 入れ子の `run` 1 段なので、Rust のスタックを使う（release で 1 段 1〜2 KB の桁: docs/frames.md 6 章）。require の入れ子は Optcarrot で 3 段（`bin` → `optcarrot.rb` → `rom.rb` → `mapper/*.rb`）。深さの検査（`MAX_FRAMES`・ネイティブスタック）はいまの入れ子の `run` のものがそのまま効く。
  - **Fiber**: Fiber の中で require すると、その Fiber の機械スタック（16 MiB）の上で入れ子になる。トップレベルの中で `Fiber.yield` してもよい（機械スタックごと切り替わる: saruby 式に決めた理由そのもの）。特別な扱いは要らない。
  - 例外・`break`・`return`: トップレベルの `return` は IS_HOME のフレームで止まり、`run` が値を返す（CRuby と同じく残りを飛ばして `true`）。例外は `ENTRY` で `run` の Err になり、builtin が `loading` を外して Err を返す（`invoke` が builtin のフレームを降ろし、外側の `unwind` が続ける）。
- **入れ子にしない案**（builtin が「このフレームを積んで続けて」と返し、`run` の中で続ける）: Rust のスタックを使わないが、「トップレベルが終わった後に feature を足す」続きの処理を VM の側に持つ必要がある（`ENTRY` でない特別なフレームの印と、戻りの時の分岐）。`run` の `Return` の速い経路に分岐が増えるので採らない（`run` には単純な命令だけ: CLAUDE.md）。
- **ホットな経路への影響**: `run` の命令・`reload!` の形は変わらず、表の引き方が `prog.codes[id]` から `self.codes[id]` になるだけ（1.4 の試作で fib / tak / gcd −0.2〜−0.3 %、while ±0）。`slow_op` の send は `prog.sites[site]` → `self.sites[site]`（同じ形の load）。require の builtin 自体は fib / tak / while / gcd では呼ばれない。各段で 4 本の命令数を測る（6 章）。

## 5. 起動の費用

空のスクリプトの命令数（`perf stat`、3 回）は 16,544,842〜16,550,546。callgrind（1 回、16,665,180）で `main` の下の呼び出しの包含の値:

| 部分 | 命令数 | 割合 |
|---|---:|---:|
| `prism::parse` ×2（prelude と空のスクリプト。C の parse、serialize、Rust の AST への読み込み） | 5,085,721 | 31 % |
| コンパイル（`compile` が `main` に inline、`Compiler::function` ×2 の包含。BASSAN の builder と verify を含む） | 7,409,218 | 44 % |
| AST の drop（`drop_glue::<ParseResult>` ×2） | 735,020 | 4 % |
| VM のスレッド（`Vm::new` と `builtins::define` 約 0.46M、prelude のトップレベルの実行 約 1M、`Program` の drop 約 0.5M ほか） | 2,184,069 | 13 % |
| 残り（動的リンク、`lower`、引数など） | 約 1.25M | 8 % |

（callgrind の再帰の cycle の中の包含値は重複して数えるので、上は cycle の外の呼び出しの値だけを使った。割合は callgrind の合計に対して。）

- 起動の約 8 割（parse + コンパイル + drop、約 13M）は prelude（865 行）の分。行あたり約 1.5 万命令。Optcarrot の lib（6,158 行のうち既定で読むのは driver の SDL などを除いた分）を require で読むと、同じ割合なら 1 億命令の桁（Optcarrot の 180 フレームは数十秒なので無視できる。見積もりで、測っていない）。
- **require の作りとの関係**: require は prelude の事前コンパイルを要しないし、事前コンパイルも require を要しない（別の作業）。ただし 1 章の「単位」は、prelude を build 時にコンパイルして埋め込む時の受け皿になる（prelude の単位を `include_bytes!` から作り直して `add_unit` するだけで、`Vm` の側は変わらない）。そのためには `Code`・`SendSite`・`ClassDef`・`Sym`（`intern` の順序に依存する）を直列化する形が要り、`Sym` の番号を build 時と実行時で揃える手当てが要る。設計は別に書く（todo「起動の費用」）。
- 別の安い手（require と無関係、記録だけ）: 終わりの AST と `Program` の drop（合わせて約 1.3M、8 %）は、leak（1.5）か `std::process::exit` で消える。prelude の AST はコンパイルの直後に drop できる（いまは `main` の終わりまで持っている）が、drop の仕事の量は変わらない。

## 6. 段の分け方

各段で commit。関門は CLAUDE.md のとおり（`cargo build --release` と `cargo test` の警告 0、`cargo test`、触った範囲の `make test CAT=…`、最後に 1 回だけ `make test` 全体と `STRESS=1` 全体）。命令数は各段で fib / while / tak / gcd と空のスクリプト（各 3 回）。

1. **単位と大域の表（挙動を変えない）**: `CompileState` と `compile_unit`、`Unit`、`pool` を `Code` へ、`Vm` の `codes` / `sites` / `class_defs` / `strings` / `infos` / `files` / `sigs`、`add_unit`、`run_toplevel` の切り出し。prelude とスクリプトも単位として足す。
   - 確かめ方: `cargo test` と tests/rb が全部同じ出力、`--dump` / `--dump-code` の出力が前と同じ（diff）、命令数（1.4 の試作と同じ向きか）。
2. **`require` / `require_relative`**: builtin、`$LOADED_FEATURES` / `$"`、`$LOAD_PATH` / `$:`（空）、読み込み中の表、`__dir__`、`<top (required)>`。
   - 確かめ方: 新しい `tests/rb/require.rb`（と `tests/rb/require/` の下の読まれるファイル。`tests/run.rs` が `tests/rb/*.rb` だけを拾うか確かめ、読まれるファイルを拾わない置き場にする）。3.1 の表の項目（1 回目 true・2 回目 false・ローカル変数が分かれる・self・トップレベルの `def` が private・メソッドの中の require_relative・トップレベルの `return`・循環・クラス本体の中の require_relative（Optcarrot の `rom.rb` の形）を CRuby master と比べる。`GARUBY_GC_STRESS=1` でも（読み込みの途中で GC: feature の文字列・`$LOADED_FEATURES` の Array が root か）。
3. **エラー**: `ScriptError` / `LoadError`（`path`）/ `SyntaxError`、読み込みの途中の例外で feature を足さないこと、backtrace（`<top (required)>` と `Kernel#require_relative` の段）、未対応の構文の扱い（8 章の質問 4）、`require 1` の TypeError、`.so` の LoadError、最初から読まれている feature（8 章の質問 3）。
   - 確かめ方: `tests/error/` に捕まえない LoadError と require 先で投げた例外（backtrace の表示を CRuby と比べる）。rubyharness: `make test CAT=…` で require を使うものと、`ruby tools/why.rb` で `undefined method require` の 159 が何に変わったか（多くは LoadError のはず。`set` の 11 は先へ）。
4. **`load` と `-I`、Optcarrot**: `load`（毎回読む、feature に足さない、`$LOAD_PATH` → カレントディレクトリ）を入れるかは 8 章の質問 2。`-I`。最後に `bin/optcarrot --benchmark -f 180 examples/Lan_Master.nes` を素のまま（ファイルをまとめずに）流し、残る止まりどころ（Regexp などの避け方の要るもの）を docs/optcarrot.md に足す。
   - 確かめ方: checksum 59662（CRuby master と同じ）。避け方 #2・#4・#7 が残っているなら、それを入れた lib のコピー（scratch）で。

## 7. 兄弟の実装との比較

**saruby（ASTrust、`~/ruby/astrust/sample/saruby/src/builtins/kernel.rs` の `require_feature`）**: 木を歩く評価器。`require` は実行時にファイルを読み、`compile::compile_source` が `&'static Iseq`（leak した木）を返し、`run_top_iseq` が self = main・可視性 private のトップレベルのフレームを積んで走らせる（推奨の C と同じ「実行時にコンパイルして leak」の形）。ファイル名も `Box::leak`。`$LOADED_FEATURES` は本物の Array で、CRuby の `rb_feature_p` に沿った照合（拡張子の有無、`$LOAD_PATH` の下の名前）、実パスでの重複判定、読み込み中の表（スレッドごと。他のスレッドが読み込み中なら待ち、自分なら循環として `-w` の warning）を持つ。標準ライブラリは、saruby 自身が組み込みで持つ feature（`<internal:…>` の Ruby のソース）と、照合先の CRuby の `rubylibdir` の pure-Ruby のファイルを読む（3.3 の c）。`.so` は「読めない」の LoadError。

**koruby（ASTro、`~/ruby/astro/sample/koruby/builtins/kernel.c`・`object.c` の `korb_require_file`）**: AST を評価するインタプリタで、`require` はソースを読んで `korb_eval_string`（parse して評価）するだけ。読み込み済みの判定は C の配列（パスの文字列の一致）で、`$LOADED_FEATURES` は無い。**実行の前に読み込み済みにする**（例外で終わっても 2 度目は false）。`require_relative` は `current_file` からの相対。`require` は「そのまま、または `.rb` を付けてカレントディレクトリ」を探し、`$LOAD_PATH` は見ない。`stackprof`・`fiddle`・`rbconfig`・`ffi` と知らないものは LoadError にせず `false`（3.3 の b）。`load` は毎回評価し、読み込み済みにしない。

garuby の推奨は、構造（実行時にコンパイルして leak、トップレベルのフレーム）は saruby と同じで、意味論は saruby より狭く（スレッド・実パスの照合・`rubylibdir` を持たない）、koruby より CRuby に近い（`$LOADED_FEATURES`、LoadError、実行の後に足す）。

## 8. user に決めてもらう点

1. **Program の形**: (C) 単位を leak して `Vm` が表をつなぐ（推奨、`Vm<'p>` の寿命は変えない、`unsafe` 増えない）／(E) arena の crate を足して終わりに解放する／(A) `Vm` が可変の `Program` を持つ（`Rc<[Op]>` か `unsafe`）。
2. **`load` を入れるか**: 入れる（`require` と同じ道で数行。rubyharness の 16 ファイルが使う）／入れない（Optcarrot は使わない。`load` を回すと単位が漏れる: 1.6）。推奨は「段 4 で入れる」。
3. **標準ライブラリ**: (a) CRuby で最初から読まれている feature（`set` など）は false、ほかは LoadError（推奨）／(b) 知らないものは全部 false（koruby 式、why.rb は先へ進む）／(c) CRuby の pure-Ruby の標準ライブラリを読む（saruby 式）。
4. **require したファイルに garuby の未対応の構文があるとき**: その場で `file:line: not supported yet: …` を出して終了（推奨。未対応が隠れない）／`LoadError` か `NotImplementedError` として投げる（`rescue` で先へ進めるが、Optcarrot の driver 選択のような `rescue LoadError` が黙って別の道を通る）。

### 8.1 user の判断（2026-11-27）

- 1. Program の形: user「ん　gc可能にするには3しかない？」（3 = 上の A）→ lead の答え（8.2）に「おすすめでいきましょう」: **C（leak）で始め、段 1 でコードを指す型を 1 つの名前（`CodeRef`）に閉じ込めて、`&'p Code`（leak）と `Rc<Code>` の両方で命令数を測ってから決める**。`Rc` にするなら GC が単位を外す（8.2）
- 2. `load`: 「最後の段で入れる (Recommended)」
- 3. 標準ライブラリ: 「CRuby の Ruby 製 stdlib を読む」（c、saruby 式）。照合先の master の `rubylibdir` から読む。4 と合わせると、未対応の構文がある stdlib を require したプログラムはそこで終わる（未対応が見える）
- 4. 未対応の構文: 「not supported yet で終了 (Recommended)」

### 8.2 コードを GC できる形（lead、2026-11-27。未計測の見込みを含む）

GC できるには「`run` が持つ `ops` の借用を `self` から切り離したまま、単位を解放できる」ことが要る。safe に書けるのは参照数だけで、A の「Program を可変に」と一体ではない:

- **C + `Rc`**: C の表のまま、要素を `Rc<Code>`（か `Rc<Unit>`）にする。`run` は今の関数の `Rc` を 1 つ局所に持ち、呼び出しと戻り（`reload!`）で取り替える（参照数の増減 2 回と、0 になったかの分岐。fib の 1 呼び出しは約 675 命令なので、増減が 10 命令なら 1.5 % ほどの見込み。未計測）。フレームは今どおり FuncId だけ持つ
- 解放の判断は GC: メソッド表・Proc とブロック・Method オブジェクト・全 Fiber のフレーム・inline cache から届く FuncId に印を付け、印の無い単位を表から外す（走っているものは `run` の `Rc` が残す）。`load` のループでも漏れない
- `unsafe` なら参照数は要らない（生ポインタの `ops`、「走っている単位は GC が外さない」を決まりとして守る）が、インタプリタの中核に `unsafe` を置くことになる
- 段の分け方: 段 1 で表の要素の型を 1 つの名前（例: `CodeRef`）に閉じ込め、`&'p Code`（leak）と `Rc<Code>` の両方で命令数を測ってから決める、ができる

## 9. 確かめたことと確かめていないこと

確かめた（実行した）:
- 3.1 の表: scratch のテスト（`main.rb` と `sub/` の 8 ファイル）を master と 4.0.10 で流し、出力が同じ。循環の warning は master の `-w`。`--disable-gems` での最初からある feature と `$LOAD_PATH`、`-I`、捕まえない LoadError / SyntaxError / require 先の例外の表示（master）。
- 1.4 の命令数: `5e757fc` の release と、`Vec<&Code>` にした試作（scratch、commit していない）を各 3 回。両方の fib の出力が 46368。
- 5 章の内訳: callgrind 1 回（空のスクリプト）と `perf stat` 3 回。
- Optcarrot の `require` / `require_relative` の使われ方（`grep`）、rubyharness の数（`grep` と why.tsv を数える scratch のスクリプト）。

確かめていない:
- 1.4 で命令数が減った理由（逆アセンブルしていない）。時間（sp4 で測っていない）。試作は sites / pool を `prog` から引いたままで、推奨の形（`Vm` の `sites`、`Code` の中の `pool`）そのものではない。
- 推奨の作り全体（実装していない）。require の途中の GC、Fiber の中の require、`--dump` の扱いは設計だけ。
- symlink、スレッド、`to_path`、`$LOADED_FEATURES` を Ruby で書き換えた時の CRuby の挙動。
- Optcarrot の lib を読むコンパイルの費用（5 章は prelude からの見積もり）。
- rubyharness が捕まえない SyntaxError の詳しい表示まで比べるか。

## 10. 実装（req-1、2026-11-27 JST。基準 `ee8d314`）

### 10.1 段 1: 単位と大域の表、`CodeRef` の 2 通り

作ったもの（挙動は変えない）:
- `compile::Unit`（1.3 のとおり。`path` も持つ）、`CompileState`（次の FuncId・site・class_def の数、文字列の表、`opt`）、`compile_unit(st, pr, file, path, label)`。`compile` と `Program` は消した。文字列の重複の判定は全単位で共有（`HashMap`、以前は prelude とスクリプトをまとめた列の線形探索）なので、`--dump` の `string{i}` の番号は前と同じ。
- `Code::pool`（BASSAN の pool の写し）。`Code` は 152 バイト（テストの上限を 128 から直し、理由のコメントを付けた）。
- `Vm::new(out)` と `Vm::add_unit(&'p Unit)`（`codes`・`infos`・`sites`・`class_defs`・`strings`・`sigs`・`files` に追記、`caches` を伸ばす）、`run_toplevel(main, base)`（`run_main` と require が使う。`default_visibility` は自分が積んだ分だけ外す: `end_default_visibility`）。`slow_op` は FuncId でなく `&Code` を受ける（`run_body` が持っているもの）。
- main.rs: parse・コンパイル・`--dump` も 256 MiB のスタックのスレッドの中で行う（`Rc` の版は単位がスレッドをまたげない。require の parse もこのスレッドなので揃えた）。単位は `Box::leak`。
- `CodeRef<'p>` / `UnitCode` / `unit_code` / `code_ref` / `share`（code.rs）が、コードを指す型の唯一の置き場所。leak の版は `&'p Code` / `Code`。

`Rc<Code>` の版: 上の 5 つを `Rc<Code>` / `Rc::new` / `Rc::clone` にしただけでは fib +6.5 % だったので（`enter_func` が呼び出しごとに `Rc` を複製する）、`enter_func` が `Code` のフィールドを先に読んで `CodeRef` を持たない形（"rc2"）にして測った。その形は leak の版では fib +0.3 %（下の s1b）なので、leak の版には入れていない。

命令数（release、開発機、`perf stat -e instructions:u`、各 3 回の最小〜最大。bench は `~/ruby/rubyharness/bench/*.rb`、空のスクリプトは 0 バイトのファイル）:

| bench | 基準 `ee8d314` | leak（採用） | `Rc`（rc2） |
|---|---:|---:|---:|
| 空のスクリプト | 16,701,373〜16,712,452 | 16,445,580〜16,455,917 | 16,490,550〜16,499,359 |
| fib | 15,198,221,384〜227,683 | 14,747,823,916〜832,969（−2.96 %） | 15,580,653,080〜665,299（+2.51 %） |
| while | 12,866,797,697〜806,970 | 12,866,547,145〜559,658（−0.002 %） | 14,316,600,010〜609,847（+11.3 %） |
| tak | 29,935,345,734〜351,086 | 28,927,511,268〜516,426（−3.37 %） | 30,255,747,000〜749,523（+1.07 %） |
| gcd | 27,948,930,686〜957,331 | 27,132,699,704〜710,185（−2.92 %） | 28,366,993,737〜997,847（+1.50 %） |

（参考: leak で `enter_func` だけ rc2 の形 = s1b は fib 14,792,834,903〜841,639、tak 29,019,103,795〜110,416、gcd 27,202,981,393〜27,298,978,825。最初の leak の版 = s1a、main.rs のスレッドの変更の前は fib 14,747,616,905〜622,667 で s1 と同じ。）

- **推奨: leak のまま**。`Rc` は呼び出しの多い 3 本で基準より 1〜2.5 %、leak より 4〜6 % 多い。`while`（呼び出しなし）の +11 % は参照数の増減では説明できない（ループの中で `reload!` は走らない）。`run_body` の局所に `Rc` を持つと drop の後始末のためにコードの形が変わったと見ているが、**逆アセンブルしていないので確かめていない**。GC で単位を外す（8.2）なら、この差を払うか、`Rc` を `run_body` に持たない別の形（フレームの印で走っている単位を GC から守るなど）を考える必要がある。
- leak の版で減った理由も確かめていない（1.4 の試作と同じ向き。見込みは 1.4 のとおり 128 バイトの `Code` の添字計算が消えたこと。`slow_op` が `&Code` を受けて表を引き直さないことも効いているかもしれない）。
- `--dump` / `--dump-code` は tests/rb の全部と fib / tak / while / gcd で基準と同じ（162 通り、diff なし）。

### 10.2 段 2・3: `require` / `require_relative` とエラー（1 commit にまとめた: 同じ builtin の中で分けられない）

作ったもの（require.rs）:
- `Kernel#require` / `#require_relative` / `#__dir__`（private）。`$LOADED_FEATURES` と `$"` は同じ Array、`$LOAD_PATH` と `$:`・`$-I` も同じ Array（globals なので GC の root。毎回の `require` が Array を読み直す）。
- 3.2 からの変更（user の判断 3、8.1）: `$LOAD_PATH` は空でなく、照合先の `rubylibdir`（build.rs が照合先の ruby に聞く。`master` のリンクを通した名前 `~/ruby/install/master/lib/ruby/4.1.0+6`。`GARUBY_REF_RUBY` で照合先を、実行時の `GARUBY_RUBYLIBDIR` で場所を変えられる。空なら入れない）を 1 つ入れて始める。`.so` しか無いものは LoadError。
- 起動時の `$LOADED_FEATURES`: CRuby master を `--disable-gems` で起動した時の、ディレクトリの無い 11 個（`enumerator.so monitor.so thread.rb fiber.so rational.so complex.so pathname.so ruby2_keywords.rb set.rb io/wait.rb io/wait.so`）。`require "set"`・`"set.rb"`・`"enumerator"`（`.rb` が見つからず `enumerator.so` がある）は false（master で確かめた。`--disable-gems` でも gems ありでも同じ）。**garuby は RubyGems を読まないので、CRuby が gems ありの起動で読む `rbconfig.rb`・`monitor.rb`・`rubygems.rb` などは入れていない**（CRuby の既定の起動では `require "rbconfig"` / `"monitor"` は false、garuby では `rbconfig` は LoadError（archdir を `$LOAD_PATH` に入れていない）、`monitor` は `rubylibdir/monitor.rb` を読む）。
- 名前の探し方（CRuby の `rb_feature_p` と `search_required` を `.rb` だけにした形）: `.rb` で終わればそのまま、`.so` などの拡張子なら「ディレクトリの無い feature にあれば false、無ければ LoadError」、拡張子なしなら `.rb` を付ける。ディレクトリの無い feature（`set.rb`）にあれば false。絶対パス・`./`・`../` はそのまま、ほかは `$LOAD_PATH` の各要素（String のものだけ）の下。見つかったファイルの `canonicalize` が feature の名前で、`$LOADED_FEATURES` か読み込み中の表（`Vm::loading`）にあれば false。見つからず、拡張子なしで `name.so` が feature にあれば false。
- `__FILE__` は feature の名前（実パス）。`require_relative` と `__dir__` の基準は、builtin を呼んだ Ruby のフレームの `Code::file` の実パスのディレクトリ。`-e` では `require_relative` はカレントディレクトリ、`__dir__` は `"."`（CRuby master と同じ）。
- `LoadError`・`SyntaxError`（どちらも `ScriptError` の子、`BUILTIN_CLASSES` の最後に足した）。LoadError のメッセージは `cannot load such file -- name`（`require_relative` は絶対パス）。`LoadError#path` は作っていない。SyntaxError のメッセージは prism の `format_errors` の出力（`path:line: syntax errors found` と行の表示。CRuby の `e.message` と同じ形。捕まえない SyntaxError の CRuby の表示は syntax_suggest が加わるので合わせていない）。
- 未対応の構文: `vm.out` を flush してから `path:line: not supported yet: …` を stderr に出して exit 1。
- テスト: `tests/rb/require.rb`（と `tests/rb/require/` の読まれるファイル。`tests/run.rs` は `tests/rb/*.rb` だけを拾う）、`tests/error/require_raises.rb`・`require_missing.rb`（`tests/error/require/`）、`tests/run.rs` の `unsupported_in_a_required_file`。tests/error の比較は stderr から tests/error の実パスを除いて行う（`.expected` も除いて作る）。どれも CRuby master と 4.0.10 で同じ出力。

命令数（s2、各 3 回の最小〜最大）: 空のスクリプト 16,489,113〜16,508,392（s1 から +約 4.5 万: 起動時の 2 つの Array と 11 個の String と builtin 3 つ）、fib 14,747,861,319〜880,218、while 12,866,596,263〜603,678、tak 28,927,546,622〜550,518、gcd 27,132,746,099〜749,663（s1 と同じ）。

### 10.3 段 4: `load`、`-I`、Optcarrot

- `Kernel#load(path, wrap = false)`（private）: 毎回読んで `true`、`$LOADED_FEATURES` に足さない、`.rb` は補わない。探し方は CRuby master で確かめたとおり: 絶対パス・`./`・`../` はそのまま（絶対パスにする）、ほかは `$LOAD_PATH` の各要素の下（見つかれば絶対パス）、無ければカレントディレクトリ（`__FILE__` は与えた形のまま）。`wrap` が真なら NotImplementedError。トップレベルの名前は `<top (required)>`（CRuby と同じ）。ループで `load` すると単位が漏れる（1.6、todo に積むのは lead）。
- `-I DIR` / `-IDIR`（main.rs、複数可）: `$LOAD_PATH` の先頭に順に入れる。CRuby と同じく、相対パスは絶対パスにして `..` を除く（`./` で始まるものはそのまま: master で確かめた）。
- **Optcarrot（bundling なし）**: `bin/optcarrot --benchmark -f 180 examples/Lan_Master.nes` を、garuby の起動を `garuby shim.rb bin/optcarrot …` にしただけで走らせ、**`checksum: 59662`**（CRuby master の `bin/optcarrot` と同じ）。Optcarrot のファイルは書き換えていない。`shim.rb`（scratch、repo の外）は `Struct` の代わりだけ:
  ```ruby
  # garuby has no Struct; Optcarrot makes one in opt.rb (MethodDef, used by --opt only).
  class Struct
    def self.new(*) = self
  end
  load ARGV.shift
  ```
  `-I` では「先に読ませる」ことができない（garuby に `-r` が無い）ので、`load` で `bin/optcarrot` を読む形にした（`require_relative "../lib/optcarrot"` の基準は `bin/optcarrot` 自身のファイル、ARGV は `--benchmark -f 180 …` のまま、`$0` だけが `shim.rb` になる）。shim なしでは `opt.rb:56: uninitialized constant Optcarrot::CodeOptimizationHelper::Struct (NameError)` で止まる。
  - 時間（開発機、負荷 18 前後、1 回ずつ、比べるための値ではない）: garuby 21.5 s（`fps: 8.6`、GC 5 回、割り当て 313,768,461 バイト）、CRuby master 5.3 s（`fps: 37.8`）。
  - lib を読むだけ（`require_relative "…/lib/optcarrot"`、26 feature）で 6,591,684,852 命令。`perf record` では大半が Ruby の実行（`run_body` 42 %、クラス本体で表を作る処理と見ている）で、parse・コンパイル（prism・bassan・compile の関数）は約 0.7 %（約 5,000 万命令、サンプルからの見積もり）。5 章の見積もり（1 億命令の桁）と同じ桁。
- 命令数（s4、各 3 回）: 空のスクリプト 16,496,279〜16,505,944、fib 14,747,862,013〜876,927、while 12,866,590,625〜607,137、tak 28,927,541,704〜572,263、gcd 27,132,755,423〜27,204,745,422（最大は 1 回だけ外れた。最小は s1 と同じ）。
