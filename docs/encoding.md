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
- `CR_VALID` を「非 ASCII がある」と読んではいけない（`"é a".split[1]` は `CR_VALID` のまま ASCII だけ）。ASCII だけかは `Str::is_ascii` に聞く。
- 印を付ける側の決まり: 文字の境目で切ったときだけ `part()`、どこで切ったか分からなければ `byte_part()`。書いた後に知っていることを残すのは、両方が正しいと分かっているとき（`splice`・`push_code`・`Tag::join`）。残さないと `s << x` や `s[i] = x` の loop が毎回全体を数えて二次の時間になる（tests/rb `enc_loop`）。
- 検査 build（`gc_check`・debug）の collector は、会った String の印を中身と比べ、違えば止まる（heap/object.rs の `check_string`）。`GARUBY_GC_STRESS=1` と組にすると、作った String のほとんどを見る。
- 番号は UTF-8 = 0、BINARY = 1、ほかは CRuby の番号と同じ（`Encoding.list` の順。`<=>` が番号を比べる）。UTF-8 が 0 なので、今までの constructor と機械語の literal は、書く語がそのまま正しい（UTF-8・未知）。
- Symbol: ASCII だけの名前は US-ASCII、UTF-8 として正しい非 ASCII は UTF-8（今までの表）。それ以外（BINARY の非 ASCII など）は (byte, encoding) を鍵にした別の表。`Sym` の番号は共通。
- Regexp: `RegexpData` に encoding と fixed / none の flag。プログラムの cache の鍵にも入れる。
- literal: `CompileState::strings` の鍵を (byte, encoding) にし、`Vm::strings` と並べて tag を持つ。coderange はコンパイルのときに数えておくので、literal は最初から分かっている。

## 2. 速い道

2 つの String の tag を `x`・`y` とする。

- **同じ encoding**: `x ^ y < 1 << 24`。今までの道。
- **違う**: よくあるのは `Integer#to_s`（US-ASCII）を UTF-8 に足す形。`y` に `CR_ASCII` があり `x` が UTF-8 なら今までの道（`Tag::join`）。ほかは `Encoding.compatible?` の規則（`enc::append_tag`・`compatible`）。
- **式展開**: literal が UTF-8 で、部分が UTF-8 か `CR_ASCII` なら今までの道。ほかは CRuby と同じ順に 1 つずつ足す（`concat_strings_mixed`）。例外が出るので `concat_strings` は「例外を出しうる命令」になった。
- **連結の coderange**: 両方に `CR_VALID` があれば `x & y`、なければ未知。
- **`==`**: 長さと byte を比べ、等しいときだけ encoding を見る。
- **`size`**: `CR_ASCII` か 1 byte の encoding なら byte 数。ほかは数えて、分かった coderange を header に書く（次から数えない。GC point ではない）。
- **切り出し**: 元が `CR_ASCII` なら引き継ぐ。文字の境目で切った `CR_VALID` も。`byteslice` は `CR_ASCII` だけ。
- **書き換え**: `with_string` / `string_mut` は入口で未知に戻す。引き継ぐのは `string_append` と、結果の分かる builtin だけ。
- **hash**: ASCII だけでない非 UTF-8 の String は encoding を混ぜる。

束 2（`size`・`<<` の機械語化）では、`size` は「32 bit の load、`CR_ASCII` の test、`len` の load」、`<<` は「2 つの tag の xor と比較」になる。

## 3. 対応する encoding

- 段 1: UTF-8・US-ASCII・ASCII-8BIT。中身を持つ操作の全部。
- 変換（`encode`）: UTF-8/16/32・US-ASCII・BINARY・ISO-8859-1・Windows-1252（表は 32 語）は段 1 と一緒に入れた。
- 段 2: `Encoding::Converter`、EUC-JP・Shift_JIS・Windows-31J（JIS X 0208 の表が要る。94 × 94 の u16 で 17.7 KB、EUC-JP の 3 byte の JIS X 0212 にもう 17.7 KB。CRuby の変換の結果から作る）。
- ほか: `Encoding.list` は CRuby と同じ 103 個を名前・別名・dummy・ASCII 互換かつきで出す。文字の区切りは 1 byte のものと、EUC / Shift_JIS 型・UTF-16/32 が正しい。変換は `ConverterNotFoundError`。

## 4. 影響する所

(1) 結果の encoding: `Integer#to_s`・`Float#to_s`・`nil.to_s` は US-ASCII、`pack` は template しだい、`Random.bytes`・`File.binread`・`read(n)` は BINARY、`inspect` は default_external。
(2) 2 つの String を合わせる操作: `+` `<<` `concat` 式展開 `join` `%` `sub` `gsub` `tr` `delete` `split` `index` `[]=` `ljust` `start_with?` `casecmp`。合わなければ `Encoding::CompatibilityError`。
(3) 文字の区切り: `size` `[]` `chars` `chop` `reverse` `succ` `ord` `each_grapheme_cluster` Regexp の `char_index`。
(4) `String::from_utf8_lossy` を通る所（文字を U+FFFD に変えてしまう）: 今 60 か所。byte のまま扱うか、表示だけのものと確かめる。
(5) compiler: `# encoding:`・`\x`・`\u` の literal。prism の flag（`FORCED_UTF8` / `FORCED_BINARY`）で決まる。
(6) Regexp の match: 壊れた String は ArgumentError、encoding が合わなければ CompatibilityError。

## 5. 実装の場所

- `enc/mod.rs`: `Enc`・`Tag`・`Str`、文字の区切り、2 つの String を合わせる規則（heap を知らない）。`enc/table.rs`（103 個の名前）と `enc/uni.rs`（表示できる文字・数字・grapheme cluster の表）は CRuby から作った（trials の `gen_table.rb`・`gen_uni.rb`）。
- `heap/object.rs`: `str`・`tag`・`set_tag`・`coderange`。`vm_str.rs`: VM と組み込みが共有する読み書き、`Builder`（足しながら encoding を決める）。
- `strings.rs`: 文字を見る String の method。`encoding.rs`・`encoding.rb`: `Encoding`・`force_encoding`・`encode`・`scrub`（最初に使うときに読む）。
- 例外の class は encoding.rb にあるので、`Vm::encoding_class` が読み込んでから raise する。raise するときだけ GC point になる。

## 6. CRuby との違い（2026-12-24、97ba7325bc と比べた）

総当たり（3 つの encoding × 7 種の中身 × 219 の操作、2 つの組も）で残したもの:

- `lines(sep)` で `sep` が文字の途中で切れるとき、CRuby は切れた行を「壊れていない」と言う（CRuby の coderange の誤りと見る）。
- `1.to_s << 200` は CRuby では US-ASCII のまま、`"1".encode("US-ASCII") << 200` は BINARY（coderange が数えてあるかで変わる）。garuby はどちらも BINARY（壊れた String に足すときだけそのまま）。
- 壊れた UTF-8 の `grapheme_clusters` が、CRuby では途中で切れた最後の文字を落とす。garuby は落とさない。
- 結果の encoding が違うもの（中身は ASCII だけ）: Struct・Data・Set・Enumerator・ENV の `inspect` と `full_message` は CRuby が BINARY、garuby が UTF-8。`Encoding#inspect`・`detailed_message` は US-ASCII と UTF-8。
- rubyharness で残した後退 3 行: `Proc#to_s` の encoding（`def self.to_s` を持つ subclass）、`StringIO.new(s, "r:UTF-32LE")` の mode の encoding を見ない、`x = 1 # encoding: ..` 形などの magic comment の位置（`eval`）。
- CRuby の誤りと見て合わせていないもの: 例外を出す `squeeze!` / `delete!` が書きかけを残す、`tr_s("^a", ..)` が非 ASCII に何もしない、UTF-16 の名前の NoMethodError の `message` が例外（cruby-oddities 65〜69）。
- 番号で引く Symbol の表示: UTF-8 でない名前は、例外の文面で `"\xC3\xA9"` と出る（CRuby は byte のまま）。
- 1 byte の Latin 系（ISO-8859-1・Windows-1252 など）の非 ASCII の文字に、大小の変換と `succ` が効かない（CRuby は `"\xE9"` を `"\xC9"` に）。
- Regexp の中の文字は `char` で持つ。GB18030 の 4 byte の文字は数が `char` に入り切らず、U+10000 より後のうち一部は 2 つが同じ文字に見える（docs/todo.md）。
- UTF-16 / 32 の小さい差: 文字の大きさで割り切れない長さの String の `s[1, 3]`（nil / `""`）、Regexp、`Regexp.union`、`split(" ")` の UTF-16 の区切り、`"%5s"` の幅、`encode` の誤りの中の「次の byte」、改行の飾りつきの変換で壊れた source。
- 例外の種類だけの差: `unpack` の壊れた書式、`encode(replace: 壊れた String)`、`File.exist?` の UTF-16 の名前。
- 無いもの: `Encoding::Converter`、EUC-JP・Shift_JIS ほかの変換、`crypt`、UTF-8 でない名前（変数・メソッド）のある source、`-E` / `-K`。

## 7. 費用（1 回の命令数、前 = ce1fe7c、後 = e6372b9、review の直しと interrupts・refinement を含む）

`+` などの検査は 1 回に 11〜30 命令。`size`・`gsub`・`each_char` は減った。UTF-8 の String で中身が ASCII だけのもの。ほかの組（多 byte・US-ASCII・BINARY）と CRuby・YJIT の列、方法は `~/ruby/src/trials/2026-12-24-garuby-encoding/`。

| 操作 | 前 | 後 | `--jit` 前 | 後 |
|---|---:|---:|---:|---:|
| plus | 363 | 388 | 380 | 410 |
| ltlt | 530 | 552 | 343 | 367 |
| eq | 233 | 242 | 274 | 288 |
| dup | 400 | 413 | 323 | 339 |
| interp | 402 | 426 | 510 | 533 |
| aref_2 | 601 | 592 | 496 | 490 |
| size | 190 | 149 | 95 | 64 |
| size_long | 451 | 149 | 356 | 65 |
| to_s | 285 | 285 | 208 | 210 |
| to_sym | 550 | 547 | 481 | 473 |
| hash_ref | 1147 | 1178 | 1280 | 1312 |
| match | 5578 | 5799 | 5061 | 5289 |
| gsub | 5503 | 3832 | 5053 | 3400 |
| split | 1703 | 1899 | 1446 | 1647 |
| each_char | 2666 | 2344 | 2525 | 2201 |

13 ベンチの命令数（ref1 の 01f7b75 と e6372b9、`tools/bench_counts.sh`）は、alloc_small がインタプリタ +1.23 % / `--jit` +2.70 %、ほかの 12 本はどちらも ±0.07 % 以内。

header の bit の割り当て（1 章の表）は C API の互換層（cext-1）も前提にする。変えるときは知らせる。
