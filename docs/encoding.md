# String ごとの encoding（enc-1、2026-12-24）

意味は CRuby と同じ。よくある形（UTF-8 / ASCII どうし）は、header の語の比較 1 回で今までの道に入る。

## 1. 表し方

String の header の 2 語目の下位 32 bit（`tag`。offset 8〜11）に全部入れる。object は大きくならない。

| bit | 中身 |
|---|---|
| 0〜7 | `kind` |
| 8〜15 | `flags`。bit 13 = `CR_VALID`（壊れた byte が無いと分かっている）、bit 14 = `CR_ASCII`（ASCII だけと分かっている。`CR_VALID` も立てる） |
| 16〜23 | `words` の下位。String ではいつも 4 |
| 24〜31 | encoding の番号（`Enc`、UTF-8 = 0） |

- `words` は 16 bit だが、String の大きさは固定（block は別に大きさを持つ）なので上位 8 bit が空いている。`words` を大きさとして読む 2 か所（`walk`・`Collector::drain`）は String を先に分ける。世代別 GC のための `OLD` / `REMEMBERED` は残す。
- coderange は「分かっていること」だけを表す。どちらも立っていなければ未知（いつでも正しい）。`CR_VALID` だけなら「壊れていない。ASCII だけかは未知」（CRuby の VALID は非 ASCII を含むの意味なので、ここは違う）。`CR_ASCII` だけなら「壊れている」。
- 番号は UTF-8 = 0、BINARY = 1、ほかは CRuby の番号と同じ（`Encoding.list` の順。`<=>` が番号を比べる）。UTF-8 が 0 なので、今までの constructor と機械語の literal は、書く語がそのまま正しい（UTF-8・未知）。
- Symbol: ASCII だけの名前は US-ASCII、UTF-8 として正しい非 ASCII は UTF-8（今までの表）。それ以外（BINARY の非 ASCII など）は (byte, encoding) を鍵にした別の表。`Sym` の番号は共通。
- Regexp: `RegexpData` に encoding と fixed / none の flag。プログラムの cache の鍵にも入れる。
- literal: `CompileState::strings` の鍵を (byte, encoding) にし、`Vm::strings` と並べて tag を持つ。coderange はコンパイルのときに数えておくので、literal は最初から分かっている。

## 2. 速い道

2 つの String の tag を `x`・`y` とする。

- **同じ encoding**: `x ^ y < 1 << 24`。今までの道。
- **違う**: よくあるのは `Integer#to_s`（US-ASCII）を UTF-8 に足す形。`y` に `CR_ASCII` があり `x` が UTF-8 なら今までの道。ほかは `Encoding.compatible?` の規則（関数、cold）。
- **連結の coderange**: 両方に `CR_VALID` があれば `x & y`、なければ未知。
- **`==`**: 長さと byte を比べ、等しいときだけ encoding を見る。
- **`size`**: `CR_ASCII` か 1 byte の encoding なら byte 数。ほかは数えて、分かった coderange を header に書く（次から数えない。GC point ではない）。
- **切り出し**: 元が `CR_ASCII` なら引き継ぐ。文字の境目で切った `CR_VALID` も。`byteslice` は `CR_ASCII` だけ。
- **書き換え**: `with_string` / `string_mut` は入口で未知に戻す。引き継ぐのは `string_append` と、結果の分かる builtin だけ。
- **hash**: ASCII だけでない非 UTF-8 の String は encoding を混ぜる。

束 2（`size`・`<<` の機械語化）では、`size` は「32 bit の load、`CR_ASCII` の test、`len` の load」、`<<` は「2 つの tag の xor と比較」になる。

## 3. 対応する encoding

- 段 1: UTF-8・US-ASCII・ASCII-8BIT。中身を持つ操作の全部。
- 段 2: `encode` / `Encoding::Converter` で UTF-16/32 LE/BE・ISO-8859-1・Windows-1252（表は 32 語）・EUC-JP・Shift_JIS（JIS X 0208 の表が要る。入手元は CRuby の `enc/trans/JIS`）。
- ほか: `Encoding.list` は CRuby と同じ 103 個を名前・別名・dummy・ASCII 互換かつきで出す。文字の区切りは 1 byte のものと、EUC / Shift_JIS 型・UTF-16/32 が正しい。変換は `ConverterNotFoundError`。

## 4. 影響する所

(1) 結果の encoding: `Integer#to_s`・`Float#to_s`・`nil.to_s` は US-ASCII、`pack` は template しだい、`Random.bytes`・`File.binread`・`read(n)` は BINARY、`inspect` は default_external。
(2) 2 つの String を合わせる操作: `+` `<<` `concat` 式展開 `join` `%` `sub` `gsub` `tr` `delete` `split` `index` `[]=` `ljust` `start_with?` `casecmp`。合わなければ `Encoding::CompatibilityError`。
(3) 文字の区切り: `size` `[]` `chars` `chop` `reverse` `succ` `ord` `each_grapheme_cluster` Regexp の `char_index`。
(4) `String::from_utf8_lossy` を通る所（文字を U+FFFD に変えてしまう）: 今 60 か所。byte のまま扱うか、表示だけのものと確かめる。
(5) compiler: `# encoding:`・`\x`・`\u` の literal。prism の flag（`FORCED_UTF8` / `FORCED_BINARY`）で決まる。
(6) Regexp の match: 壊れた String は ArgumentError、encoding が合わなければ CompatibilityError。
