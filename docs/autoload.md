# `autoload`・`const_added`（rails 束 1A）

2026-12-24（rails-1c）。照合先は CRuby master（97ba7325bc）の variable.c。コードは `crates/garuby/src/autoload.rs`。

## 1. 持ち方

- 登録した定数は、値の表（`ConstTable::map`）には**入れない**。名前の列（`constants` が見る順）と、別の表 `Autoloads::pending`（`(class, 名前)` → feature の path）に置く。値を直接引くコードは「無い」と答えるだけで、印を値として渡してしまうことが無い
- 名前ごとの数（`Autoloads::names`）があり、`may_autoload(名前)` が偽なら何も変わらない。`autoload` を使わないプログラムの費用は、定数の cache が外れた後の空の表の検査だけ
- 可視性（`private_constant`・`deprecate_constant`）は、class の表の名前の一覧をそのまま使う

## 2. いつ読むか

- 読む: 定数の参照（書いた場所の外側 → 祖先。**印のある所で止まる**）、`A::B`、`const_get`、`module X` / `class X`（その class 自身の印だけ）
- 読まない: `defined?`・`const_defined?`・`constants`・`autoload?`・`const_source_location`（登録した行）・`private_constant`・`remove_const`（nil を返す）
- 探す前に、道の途中の印を先に読んでおく（`autoload_lexical`・`autoload_search`）。その後はふつうの探し方。値の無いまま残った印（feature はもう読まれていて、定数ができなかった）は、外側の class の途中にあれば**外側の探索をそこでやめて**祖先へ移り、祖先の途中にあれば飛ばして先へ行く（CRuby の `am == klass` の `break` と同じ）
- 字句の参照で読んだときは、その 1 回だけ、印のあった class の値を返す。file がより近い class にも同じ名前を作っていれば、次からはそちら
- `require` は main への普通の呼び出し。利用者が上書きした `Kernel#require`（Zeitwerk・rubygems）を通り、偽を返せば定数はできなかったことになる
- feature がもう読まれていれば印は無いのと同じ（`autoload?` は nil、`const_defined?` は false、字句の `defined?(X)` だけは "constant"。CRuby と同じ）

## 3. 読んでいる間

- 読んでいる fiber が、印のある名前に代入した値は、印の中（`Pending::value`）に置く。見えるのはその fiber だけ。`require` が真を返したら、同じ feature の値を全部、表に移す
- 途中で例外が出たら印はそのまま残り、次の参照でもう一度読む。前の回に作りかけた class は、次の回の `class X` が開き直す（CRuby と同じ）
- 別の fiber が参照すると ThreadError（CRuby は Mutex。`deadlock; lock already owned by another fiber ...`）
- その file を path で直接 `require` した場合は、印を読みに行かずに定義する
- 読んでも定数ができなければ印を消して NameError（`-w` で `Expected ... to define ... but it didn't`）

## 4. cache と機械語

- 登録・解決・削除は、定数の代入と同じ `CONST_SERIAL` と `consts_changed` に載る
- 機械語に埋める定数を探す `lookup_const_now` は、道の途中に印があれば「無い」と答える。その読みはインタプリタがする

## 5. `const_added`

代入・`class` / `module`（本体の前、`inherited` より前）・`autoload` の後に呼ぶ。誰かが `const_added` を定義するまで（`Vm::hooks` の bit）は、何も探さない。

## 6. 名前

無名の module の中の class の名前（`::C1` になっていた）は、代入のときに付ける。CRuby と同じく、親に名前が無い間は `#<Module:0x...>::C1`、親に名前が付いたときに中も一緒に付け直す（`Vm::name_class`）。Zeitwerk が dir から作る名前空間（`const_set(:X, Module.new)`）の下の class が、この形になる。

## 7. 残っている違い

- 読んだ file が、より近い class にも同じ名前を作ったとき、`A::B` と `const_get` は最初の 1 回から近い方を返す（CRuby は 1 回だけ印のあった方）
- CRuby の inline cache は、読み込みに失敗した回に file の中で読んだ値や、読み終わった印の上に `const_set` した後の古い値を返し続けることがある（master 97ba7325bc）。garuby は返さない

- `Warning[:deprecated]` を付けた参照（`A::B`・字句）は、前からの NotImplementedError のまま
- 特異クラスを定数に入れても `name` は nil（CRuby はその定数の名前）
- Thread は無い（束 6）。別の Thread が同じ file を読むのを待つ形は、そのとき試す

## 8. 試験

tests/rb `autoload_1225`・`const_added_1225`・`class_names_1225`、fuzzer の `args_mix`（印が後から近くに付く・`require` が文字列を評価する形）。Zeitwerk 2.7.3 と 2.8.2 は手を加えずに動く（遅延・`eager_load`・`reload`・`unload`・`for_gem`・`collapse`。rails-1d の File / Dir と合わせた木で）。
