# 正規表現（re-1、2026-12-24）

意味は CRuby（Onigmo、master 97ba7325bc）と同じ。中身は自前で、`crates/garuby/src/regexp/` に全部ある。`unsafe` と外の依存は無い。

## 1. 作り方の選択

| 案 | 良い所 | 悪い所 |
|---|---|---|
| (a) astrust の astrogre を移す | パターンの対応と Unicode の表がある | 手書き約 9,000 行が ASTrust の runtime（ノードの生成器、AOT の `dlopen`、生ポインタのノード、`unsafe` 約 200 行）と結び付く。照合が機械のスタックの再帰。user の決定は「runtime は共有しない、参考にする程度」 |
| **(b) 自前** | 依存と `unsafe` が無い。割り込み・encoding・GC の都合に合わせられる。命令列なので後で JIT にできる | 書く量。Onigmo と同じにする手間 |
| (c) Onigmo の C を組み込む | 振る舞いが同じ | C 約 2 万行と `unsafe`、CRuby の内部（警告・例外・割り込み）への依存。同じエンジンを比べることになり、最高速を目指す場所が無い |

(b) にした。**parser・木・木の変形は Onigmo の手順をそのまま追い**（同じ token、同じ節点、同じ順の変形）、命令列と照合器は自前にした。
可否・エラーと警告の文面・空の繰り返しでの捕捉・`Regexp.linear_time?` は木の形で決まるので、こうすると偶然でなく同じになる。

## 2. 構造

```
source → pre.rs（re.c の前処理: \xHH・\u・コメント・encoding を決める）
       → parse.rs・class.rs（token、木、文字集合）
       → tree.rs（名前の無い群を外す、\g の再帰、畳み込みの展開、後読みの長さ、空の繰り返し、a*b を (?>a*)b に）
       → compile.rs（命令列、探し方の情報）→ exec.rs（照合器）
uni.rs + uni.bin: Unicode 18 の property 696 個・名前 957 個・畳み込み（127 KB。使うときに 1 つずつ読む。tools/gen_regexp_uni.rb で作る）
mod.rs: Regexp・MatchData・`$~`・String の sub / gsub / scan / split。regexp.rb: めったに呼ばない method（最初の呼び出しで読む）
```

- 1 つの Regexp は encoding ごとの program を持つ（CRuby の `rb_reg_prepare_re` と同じ。`/\w/i` は ASCII の String には ASCII の program、`"é"` には UTF-8 の program）。
- literal は評価のたびに作らず、1 つの frozen な object。compiler はパターンを単位（`Unit.regexps`）の表に置いて `get_regexp` を出し、VM が最初の評価で作って `Vm::regexps`（GC の root）に置く。誤りは compile のときに SyntaxError、警告は CRuby と同じ行に出す。
- 式展開のある literal は断片の配列を `Regexp.__dynamic` に渡す（program は source と flag で cache する）。`/o` は隠れた global に 1 度だけ。`if /re/` は `/re/ =~ $_`。

## 3. 照合器

- 明示の stack の backtracking。entry は 20 byte で、機械のスタックは深さによらない。
- **heap を知らない。** 文字列は借用した slice で、写さない（`match?`・`=~`・`index`）。照合の間に GC は起きない。
- **割り込みと timeout**: 失敗の回数 4,096 回ごとに見る。signal が来ていたら `Stop::Pause` で VM に返る。続きは `Matcher` の中の数字だけなので、VM は文字列を写して handler を動かし、写しの上で続ける。`Regexp.timeout` も同じ所で見る。
- **時間の爆発**: CRuby と同じく、失敗が「長さ × 選択の数」を超えたら、そこから「この命令・この位置は失敗した」を 2 bit ずつ覚える（`Memo`）。後方参照・再帰・条件・absence・入れ子の回数つき繰り返しがあると使えない（`linear_time?` が false）。step の上限は無い。
- 速い道:
  - 1 文字の集合の繰り返しは 1 命令（`Run`）で、stack の entry も 1 つ（位置の範囲）。後ろに来る byte が分かっていれば、そこだけを試す
  - 選択とループは、次の byte の表で「こちら / 残り」を決め、要らない entry を積まない（`Branch`）
  - 探すとき: `\A`・`^`・`.*` の印、先頭の literal（32 byte ずつ探す）、先頭の byte の集合、どこかに必ずある literal、最小の長さ
  - `match?` は捕捉を記録しない

## 4. 試験

- `tools/refuzz`: seed ごとに乱数の正規表現と文字列を作り、CRuby と比べる（位置・捕捉・`match?`・`scan`・`gsub`・`rindex`・`split`・`start_with?`・`linear_time?`・エラーの文面）。
- railsbench の 1,078 個（`~/ruby/src/trials/2026-12-24-garuby-rails-gap/tables/regexps.txt`）を 19 個ずつの文字列で比べる。
- `GARUBY_RE_MEMO=1`: 失敗の記録を最初の失敗から使う。記録の誤りは、普段は長い照合でしか出ないので、refuzz と tests/rb をこれでも流す（関門の段 `refuzz`）。
- jitfuzz の `regexp_mix`: 機械語・GC・例外の handler の周りの照合（`$~`・`$1`・literal・`/o`）。

## 5. 残っている CRuby との違い

- EUC-JP・Shift_JIS のパターンの `\p{Greek}` などの文字集合（表が UTF-8 のものだけ）。ISO-8859-* の非 ASCII の文字の大小と `\w`。
- `Regexp.allocate.inspect` の形。照合の途中の String を変えても「temporarily locked」にならない（handler が動くときは写しの上で続けるので、壊れはしない）。
- frozen でない String に照合したとき、MatchData は本文を写す（CRuby は共有する）。長い String への `=~` を繰り返すと、その分だけ遅い。
- prism でなく自前の compiler が見つけた SyntaxError に、CRuby の source の抜き書きが付かない。
- CRuby の誤りと見て合わせなかったもの 2 件: 回数つきの繰り返しの中の群が始まりより前で終わる、照合があるのに nil（`~/ruby/src/trials/2026-11-24-cruby-oddities/` の add84・add85）。
