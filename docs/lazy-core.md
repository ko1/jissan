# 初めて使うときに読む組み込みと、その表

2026-12-25（call-1）。コードは `crates/garuby/src/lazydefs.rs`、表を作るのは `crates/garuby/build_lazy.rs`。

起動の命令数を増やさないように、組み込みの多くは初めて使うときに読む Ruby の file（ext.rb・late.rb・lazy.rb・enumx.rb・pack.rb・set.rb・regexp.rb）にある。**どの class に、どの名前の method があり、どの file にあって、可視性は何か**は build 時に分かるので、表にして実行ファイルに埋める（user 2026-12-25「組み込みなら static に情報わかるので簡単なdbはexecutableに埋められる」）。

## 1. 表

- `build.rs` が file の文面から作る（`OUT_DIR/lazydefs.rs`: `CLASSES`、`CLASS_FILES`、名前順の `DEFS`）。読むのは class の本体の `def`・`def self.`・`class << self`・`alias`・`alias_method`・`attr_*`・`define_method(:x)`・`private` ほか・`module_function`。file の中のブロックで作る method（`%i[..].each { define_method }`）は読めない。今あるのは読み込みで初めてできる class（`Enumerator::Lazy`）の中だけ
- Rust で定義する method は、file に `#: def self.kill(*)` の形の行で書く（Ruby には注釈）
- 読み込みで初めてできる class（`SystemExit`・`Enumerator::Product`）の method は入れない。読む前に探されることが無い
- **表と実体が同じこと**は unit test `the_table_is_what_the_files_define` が見る。file を 1 つずつ実際に読み、表だけにある・実体だけにある・可視性が違う・読む前からある、を全部挙げる。file を直して表が追いつかなければここで落ちる（`__` で始まる、その file だけが使う Rust の関数は見ない）

**file や method を足すとき**: 上の 7 つの file に method を足すだけなら、build.rs が表を作り直すので何もしなくてよい（書き方が表の読める形でなければ、上の unit test が「実体だけにある」と言う）。Rust で定義するものは `#: ` の行を足す。新しい file を足すなら、build_lazy.rs の `FILES`、lazydefs.rs の `File`・`FILES`、`Vm::load_core` の読み方の 3 か所。同じ名前の method が祖先の遠い方に前からある形（`Kernel#spawn` と `Process.spawn`）は、近い方が表にあれば正しく見つかる。近い方の class が読み込みの前から在ることだけ確かめる。

## 2. 探し方

- 祖先を順にたどる普通の探索（`lookup_entry`・`find_super`・refinement の `lookup_steps`）は、class の表に無ければ `Vm::entry_at` が埋めた表も見て、まだ読んでいない file のものなら `Method::Lazy(番号)` を返す。**その class の位置で見つかる**ので、祖先の遠い方にある利用者の同名の method（`class Object; def between?`）に負けない
- 費用: 見るのは、読んでいない file が method を足す class（`LazyDefs::has` の bit）だけ。名前は Symbol ごとに 1 回だけ文字列で引いて覚える（`LazyDefs::names`）
- `Method::Lazy` は method の表にも inline cache にも入らない。`send_cache` には入るが、読み込みで serial が変わる。機械語は `Method::Lazy` を相手にしない（知らない種類として、普通の呼び出しになる）
- 呼ぶと（`invoke_lazy`）、引数を register に置いたまま（GC の root）file を読み、できた method を呼ぶ
- 答えだけなら読まない: `respond_to?`・`method_defined?` ほか・`instance_methods` ほか・`defined?`・可視性のエラー。method の中身を写す・残すときは読む（`Vm::settle`: `alias`・`method`・`instance_method`・`private :x`・`remove_method`・`module_function`、class の `dup` は `load_core_of`）。`Method#arity` は Method を作る時点で読む
- 利用者が先に同じ class に定義・undef していれば、読み込みはそれを置き換えない（`user_defs`、前から）

**cache を通さない探索（`lookup`・`lookup_entry`・`find_method`、約 90 か所）** は、名前が表にあると祖先ごとに `entry_at` をたどるぶん重くなる。通る操作 40 種の命令数を表の前後で比べて（trials/2026-12-25-garuby-callkinds の `call1-lk.rb`・`call1-lookups.tsv`）、増えていた変換（`check_conversion`・`check_funcall`: `a, b = obj`・`[*obj]`・`Array(obj)`・`coerce`・`to_int`）を `send_lookup` に移した。まだ増えているのは、method を物として扱う操作: `method(:v)` +111 命令、`instance_method` +103、`define_method` +227、`defined?(q.x)` +83。

## 3. 無かったことの記憶

inline cache は「この class にはこの名前の method が無い」（`Method::Missing`）も覚える。定義・`include`・読み込み・`remove_method` は `Vm::serial` を変えるので消える。private・protected で呼べなかった場合と、refinement のある所は覚えない。

`method_missing` が `def` なら、`call_site` は引数を 1 つずらして、その method の frame を直接積む（入れ子の `run` に入らない）。

## 4. 見せる形

Ruby で書いた組み込みは、CRuby では C の関数なので、`parameters` と `arity` も C の関数のように答える（`method.rs` の `shown_as_c`: 数が決まっていれば名前の無い `:req` をその数、そうでなければ `[[:rest]]` と -1）。CRuby でも Ruby で書かれている `Kernel#clone`・`String#unpack`・`unpack1` は除く（`Class` だけは C の `clone` を持つので、`Class` の実体から取った `clone` は持ち主も `Class` と答える）。持ち主が CRuby と違う 5 つは `lazydefs.rs` の `OWNERS` が `owner` の答えだけを直す。

`ruby tools/core_shapes.rb <garuby>` が、表の method 全部の owner・parameters・arity・可視性を CRuby と並べる。2026-12-25 の値（CRuby にある 313 個のうち同じもの、直す前 → 後）: owner 308 → 313、parameters 89 → 300、arity 293 → 302、可視性 313 → 313。残りの 13 個は docs/todo.md。

## 5. 表に載せていないもの

File・Dir・Time・IO・Encoding・ENV（class ごとの `method_missing` で読む）と、Rational・Complex・encoding の stub（method の表に実体がある）は前のまま。
