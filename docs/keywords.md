# キーワード引数と省略できる引数

2026-12-25（call-1）。照合先は CRuby master（fc64ea34e8）。

考え方: **呼ぶ側に書かれた名前の組と、受ける側の宣言は、どちらもコンパイル時に分かる**。だから「どの仮引数に、どの引数が行くか」の列は、呼び出しの場所と受ける関数の組について 1 度作れば変わらない。Hash は、それが要る受け手（native・`**rest`・キーワードを取らない method）に渡すときにだけ作る。

## 1. 呼ぶ側

`Insn::Send` と `Insn::Super` の `kw`（`insn::Keywords`）:

- `None`: キーワードなし
- `Names(n)`: 引数の列の終わりが、名前の列 `n`（`Vm::kw_lists`、unit の表）の順に並んだ値。鍵がすべて Symbol の literal で、`**` も `*a` も無い呼び出し（`f(a, k: 1)`・`f(k:)`）と、`*rest`・`**rest` の無い method の引数なしの `super`
- `Hash`: 最後の引数がキーワードの Hash。それ以外（`f(**h)`・`f("a" => 1)`・`f(*a, k: 1)`・`yield(k: 1)`）と、`GARUBY_NO_OPT=1` のすべて（2 つの形の結果が同じことを、テストと fuzzer が見る）

`f(k: x, k: y)` は x も y も評価し、前の方を落とす（CRuby と同じ。Hash の順番も後の位置）。

## 2. 受ける側

仮引数の register の並び: 必須・省略できるもの・`*rest`・後ろの必須・**キーワード 1 つに 1 つずつ（必須のものが先）**・`**rest`・（block の）`&b`。`**nil` は register を持たない（`Code::nokey`）。

- 渡されなかった省略できる引数とキーワードの register は UNDEF。本体の初めの `argument_missing` の分岐が既定値を入れる。UNDEF はその分岐と、合流の引数にしか出ない。変数（`binding` や block が見る環境も）には入らない
- 既定値の順番（CRuby に合わせる）: ① 渡されたキーワードと、**定数の既定値**（nil・true・false・数・`2r`・`3i`・Symbol・式展開の無い正規表現・`__LINE__`・`__ENCODING__`。String は違う）が先に変数に入る、② 省略できる位置引数の既定値、③ 残りのキーワードの既定値。② と ③ の間、まだ決まっていない変数は nil に見える。①を先にするのは、式の既定値があるときだけ（無ければ順番は見えない）
- 数の検査と、足りない・余分の検査は、本体のコードではなく VM の入口がする。順番は `**nil` → 位置引数の数 → 足りない → 余分。どの既定値よりも先。frame を積んでから投げるので、backtrace の先頭は受ける側の `def` の行（位置引数の数の誤りも同じにした。受ける側が組み込みの Ruby なら、C の method と同じく呼ぶ側の行）

## 3. 道

| 呼び出し | 道 |
|---|---|
| 受け手が `Code::direct`（必須・省略・キーワードだけの method）で、block も `*a` も無く、数と名前が合う | `Vm::bind_site` の列。下 |
| `Names` で、受け手が `*rest`・後ろの必須を持つ、block がある、`super` | `enter_names`: 名前をその場で突き合わせて register に置く。Hash は作らない |
| `Names` の `C.new`（`new` という名前の普通の呼び出しで block なし。`super`・alias・`&b` は backtrace に `Class#new` の行が要るので通さない。ふつうの object の class で、`initialize` がキーワードを取る） | `new_names`: object を作り、`enter_names` で `initialize` へ |
| `Names` で、それ以外（native・`send`・`method_missing`・Proc・`**rest`・足りない・余分） | `collect_keywords` で Hash にしてから、`Hash` の道 |
| `Hash` で、受け手がキーワードを取る | `bind_keywords`: Hash を引いて register へ。`**rest` は 6 |

**列**（`Vm::bound`）は、仮引数ごとに「呼ぶ側のどの register から写すか、または渡されない」。中身は (site, 関数) だけで決まるので `bound_of` に覚えて作り直さない（1 つの site が class を行き来しても同じ列を使う）。どの method を呼ぶかは今までの inline cache（serial と class）が決め、列はその `args` に番号で入る（`nargs` が `BOUND`、`fast` は 0 なので `send_op` の速い道と機械語の古い条件には掛からない）。無効化の仕組みは増えていない。

## 4. 機械語

`Vm::site_call` が、`send_op` の速い道と列の両方を `Callee` にする。列のある site の `Kassan::Call` は、引数が仮引数の並びになり、渡されない所は UNDEF の定数（register を持たない。`jit_op` に戻るときは書かない）。受ける側の frame は、すべての register を呼ぶ側が書いた普通の frame なので、side exit・GC の root・deopt の状態に新しいものは無い。`new` も同じ列を `initialize` に使う。

`argument_missing` は UNDEF との語の比較（`FixnumCmp`）。method を呼ぶ側に展開すると（docs/jit-inline.md）、渡したか渡さなかったかは分かっているので、比較は定数になり、使わない側の枝が消える（`inline::splice` の `missing`）。

## 5. GC

値は呼ぶ側の register と、積む frame の register にしかない。割り当てがあるのは、(1) `*rest` の Array（キーワードの register を先に埋める）、(2) `collect_keywords` の Hash（引数を並べた register が root）、(3) `**rest` と、余分な鍵の一覧（frame を積んだ後。渡された Hash は root に置く）、(4) `new` の object（register と root の両方）。

## 6. 引き渡し（`m(...)`・`*rest, **opts, &blk`）

`*a` か `**h` のある呼び出しは、先頭の値・広げる Array 1 つ・キーワードの Hash を、別々の引数のまま持つ（`Splat::Tail`）。`f(x, *a)`・`f(*a, k: 1)`・`f(**h)`・`f(...)`・引数なしの `super` がこの形で、途中の Array は作らない。VM の `tail_args` が、呼ばれる側の register へ直接並べる。前の形（全部を 1 つの Array に。`Splat::Whole`）を使うのは、`f(*a)` だけのとき、キーワードが無くて広げるものが 2 つ以上か `*a` の後に位置引数があるとき、`yield`。キーワードがあって広げるものが 2 つ以上なら、位置引数を 1 つの Array にして Hash は別に渡す。

**Array**: 広げる Array は、後で評価するもの（キーワードの値・`&b`）が変数か literal だけなら写さない（CRuby の `splatarray false` と同じ考え。`changes_nothing`）。他は写してから次を評価する（Hash は `{**h}` と同じ新しい Hash に。default や `compare_by_identity` は写らない。CRuby と同じ）。

**Hash**: `**h` が 1 つだけなら、`h` をそのまま渡す。

- nil と空は何も渡さない。Hash でなければ `splat_hash` が `to_hash` を呼ぶ（`&b` の `to_proc` より前。CRuby の `splatkw`）
- 受け手がキーワードを取れば、読むだけなので写さない。取らなければ写しが最後の位置引数になる
- `**rest` が受けるのは、渡された Hash の写しから名前のあるものを除いたもの。class・default・`compare_by_identity` も写る（CRuby と同じ）。呼び出しのために作った Hash（`k: 1`、`Splat::TailOwn`）なら写さずに `**rest` にする（`Args::own`）
- 無名の `**`（`...` のものも）に何も来なければ nil（`FuncInfo::kwanon`）。読むのは呼び出し・`super`・eval だけで、プログラムからは見えない。空でも default などを持つ Hash は残す
- `ruby2_keywords` の印は、キーワードを書いていない呼び出しで、広げた Array の最後の要素だけを見る（前と同じ。`marked_args`）

### `...` はキーワードを名前のまま持つ

`def f(...) = g(...)` を `f(1, k: 2)` と呼ぶと、キーワードを Hash にせず、値と名前の番号のまま `g` へ渡す（`Vm::enter_dots`）。

| | 隠れた `...`（Array） | 隠れた `...**` |
|---|---|---|
| キーワードなし | 位置引数 | nil |
| 名前で渡された（`k: 2`） | 位置引数の後ろに、キーワードの値 | 名前の列の番号（Fixnum、`Vm::kw_lists`） |
| Hash で渡された（`**h`・native・`send` から） | 位置引数 | その Hash |

- `g(...)` では `tail_args` が Array の要素をそのまま並べ、番号があれば `call_names` へ進む。`g` が名前で受ければ Hash は 1 つも作らない。native・`Class#new`・`send`・Proc なら、そこで初めて Hash にする（`collect_keywords`）
- **落ちる形は無い。** この 2 つを読めるのは構文上 `g(...)` と引数なしの `super` だけで（method の中、その中の block・lambda・`define_method`、eval と `Binding#eval`）、どれも `tail_args` を通る。`g(*)`・`g(**)`・`g(&)` は、eval の中でも SyntaxError（CRuby と同じ）。そのために `*`・`**` とは別の隠れた名前にした。書き換える構文も無い。`binding.local_variables` には出ない
- `def f(x, y = 2, ...)` で、位置引数が `x, y` より少ない呼び出しは Hash の道（キーワードの値が `y` に入らないように）
- `*, **` や `*r, **o` は対象にしない。片方だけを読む・Hash を書き換えることができる

命令数は trials/2026-12-25-garuby-callkinds の `call2-forward.tsv`（段 3）と `call2-dots.tsv`（`...`）。

## 7. 残っている違い

- `f(**1)` の TypeError は、`f` が `def f(...)` のとき、CRuby の backtrace には `f` の行がある（garuby は呼んだ行から）
- 空の Hash の default と `compare_by_identity` は、`send(:m, **h)` を通すと `**opts` に写らない（`f(**h)` では写る）
- 印つきの空の Hash を `def m(a = 0, **nil)` に `m(*[h])` で渡すと、actual 0、expected `{}`
- lambda への `L.call(*[1], k: 1)` で引数の数が合わないとき、CRuby の message の「given」は Hash を数えない（`L.call(1, k: 1)` では数える）。garuby はどちらも数える
- 同じ `_x` を位置引数とキーワードの両方に使う形（`def z(_x, _x: 5)`）で、本体の `_x` がどちらを指すか（CRuby と違う。前から）
- `Proc#call` を通る呼び出しの backtrace に、garuby は `Proc#call` の行がある（前から）

## 8. 試験

tests/rb `forward_args_1225`（6 の形）。tests/rb `keywords_by_name`、fuzzer の `kw_mix`（宣言の形 × 渡し方 × 途中の再定義 × `new`・`super`・block・lambda。`tools/jitfuzz/README.md`）。
