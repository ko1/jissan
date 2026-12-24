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
- literal は評価のたびに作らず、1 つの frozen な object。compiler が `$re#N` という隠れた global を読む命令を出し、最初に読んだとき（`Vm::global_miss`）に作る。誤りは compile のときに SyntaxError。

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
