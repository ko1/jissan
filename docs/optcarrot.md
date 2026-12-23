# Optcarrot が garuby で何に止まるか

**2026-11-27 の調べの記録。** Optcarrot はこの日のうちに動くようになり（checksum 59662）、下の「止まる所」は全部片付いている。いまの速さは README の「Speed」。

目標「JIT なしで Optcarrot を動かす」（`docs/current_goals.md`）の最初の一歩。**garuby のコードには触らずに**、止まる理由を現れた順に調べた記録。
避け方は調べを先へ進めるための一時しのぎで、解決策ではない。

- 調べた日: 2026-11-27（JST）
- garuby: commit `2dd0479`（`cargo build --release`、`~/.local/bin/saruby-heavy` で包んだ）
- 照合先: `~/ruby/install/master/bin/ruby` = `ruby 4.1.0dev (2026-11-25T20:48:00Z HEAD 4282b7110c) +PRISM [x86_64-linux]`
- Optcarrot: `~/ruby/var/ruby-bench/benchmarks/optcarrot`（lib 6158 行、うち driver/ の SDL・SFML 等は headless では読まれない）
- 機械: 開発機（他の session と共有。調べの間 load average 3.5〜17）。時間は統制していない

## 1. 起動方法と CRuby master の出力

起動は saruby の記録（`~/ruby/src/trials/2026-11-23-saruby-ractor/bin/oc.sh`）と同じ。

```sh
cd ~/ruby/var/ruby-bench/benchmarks/optcarrot
~/ruby/install/master/bin/ruby bin/optcarrot --benchmark -f 180 examples/Lan_Master.nes
```

`--benchmark` = `--headless --print-fps --print-video-checksum --frames 180`（video / audio / input はすべて `:none`）。ROM は `Lan_Master.nes`（mapper 0 = NROM、PRG 2 バンク、CHR 1 バンク）。

| フレーム数 | CRuby master の出力 | 備考 |
|---|---|---|
| 180（`-f 180`） | `checksum: 59662`、`fps: 15.97`（この機械・この時の load） | 照合に使う値は checksum。fps は機械依存 |
| 5（`-f 5`） | `checksum: 4096` | **照合には使えない**: 最初の数フレームは真っ黒で、黒 61440 画素 × 値 15 の和 mod 65536 が 4096 になる |

checksum は最後の 1 フレームの画素（`@ppu.output_pixels`）の `pack("C*").sum`（String#sum は 16 ビット）。`-f 180` の 59662 は saruby の記録（`oc.sh` の期待値）とも一致する。

## 2. garuby でそのまま動かす

(a) そのまま:

```
$ garuby bin/optcarrot --benchmark -f 5 examples/Lan_Master.nes
garuby: --benchmark: No such file or directory (os error 2)      # 引数はスクリプトのパス（ARGV を渡す口が無い）
$ garuby bin/optcarrot
bin/optcarrot:4:in '<main>': undefined method 'require_relative' for main (NoMethodError)
```

(b) 先へ進めるため、scratch のスクリプトで lib を 1 つのファイルにまとめた（`require_relative "x"` の行を、その中身で置き換える。1 回だけ。クラス本体の中にある字下げされた `require_relative`（`rom.rb` の mapper 4 つ）は、そのファイルの直後に出す）。末尾に `Optcarrot::NES.new([...]).run` を付ける。まとめただけのファイルは CRuby master で `checksum: 4096`（`-f 5`）を出す。付録 A にスクリプトを置く。

まとめたファイル（4796 行）で garuby が最初に止まるのは `oc.rb:72: not supported yet: FloatNode`。

## 3. 止まった理由（現れた順）

「避け方」は、**まとめたファイルの側だけ**を変えたもの（garuby は無変更）。Optcarrot の行は元のファイル（`lib/optcarrot/…`）での位置。

分類: 中核 = 言語の中核、B = builtin、F = Float、R = Regexp、IO = IO・ファイル。

| # | 時点 | 分類 | メッセージ | Optcarrot のどこ | CRuby では | 避け方 |
|---|---|---|---|---|---|---|
| 1 | compile | F | `not supported yet: FloatNode` | `nes.rb:66`（`* 0.05`）、`palette.rb`（Float リテラル 45）、`driver.rb:84-86`（`Process.clock_gettime`、Float の割り算、`** -1`）。リテラルは全部で 46 | 動く | nes.rb:66 を `/ 20` に。`Video#initialize` の `Palette.*_palette` 呼びを `nil` に（headless では `@palette` はダミーの `[*0..4096]` で、`@palette_rgb` は使われない）、Palette の本体を削除。`Video#tick` を `nil` を返すだけにした（fps の表示と `Process.clock_gettime` が無くなる = ベンチ出力の `fps:` 行は出ない） |
| 2 | compile | R | `not supported yet: RegularExpressionNode`（先頭は bundle の 680 行 = `opt.rb:37`） | `opt.rb`（リテラル 8、補間つき 7、`$1`/`$~` 系 21）、`cpu.rb`（6、`$N` 3）、`ppu.rb`（7、`$N` 5）の `CodeOptimizationHelper` と各 `OptimizedCodeBuilder`。ソースを文字列で書き換えて `eval` する最適化コア生成器 | 動く。ただし **既定の起動では呼ばれない**（`opt_cpu` / `opt_ppu` が nil で、`CPU#initialize` / `PPU#initialize` の `elsif @conf.opt_cpu` を通らない。`--opt` / `--dump-*` / `--list-opts` のときだけ） | `CodeOptimizationHelper` と 2 つの `OptimizedCodeBuilder` の本体を空行にした（行番号は保つ。`Config` が `OptimizedCodeBuilder::OPTIONS` を参照するので `class OptimizedCodeBuilder; OPTIONS = []; end` を残した）。CRuby でも同じ編集後に `checksum: 4096`（`-f 5`） |
| 3 | compile | 中核 | `not supported yet: ConstantTargetNode` | `cpu.rb:14`（`CLK_1, …, CLK_8 = (1..8).map {…}`）、`apu.rb:675`（`NEXT_BITS_1, NEXT_BITS_6 = [1, 6].map do … end`） | 動く（定数への多重代入） | 1 つずつの代入に書き換えた（CLK は値を直書き、NEXT_BITS は一時のローカルに入れて 2 つに代入） |
| 4 | compile | R | `not supported yet: RegularExpressionNode`（bundle の 4607 行 = `config.rb:138`） | `config.rb:138` `if arg =~ /\A-(\w{2,})\z/` と `$1`（コマンドラインの `-bf` 形の分解） | 動く | `arg.size >= 3 && arg.start_with?("-") && !arg.start_with?("--")` と `arg[1..-1].chars` に |
| 5 | 実行（クラス本体） | B | `undefined method '>>' for an instance of Integer`（`cpu.rb:961` `opcode >> 2 & 7`） | Optcarrot 全体。呼び出し箇所の数（最適化コア生成器を除いた静的な数）: `&` 220、`\|` 85、`>>` 53、`^` 11、`~` 5。`<<` と `[]`（整数のビット参照、`i[15]`・`bits[0]`）も使う | 動く | 付録 B の Ruby の shim（`&` `\|` `^` は 1 ビットずつの繰り返し、`<<` `>>` は `*` `/` と `**`、`~` は `-x-1`、`[]` は `(x >> i) % 2`）。CRuby で本物の演算子と 19 値 × 19 値で比べ、全部一致。Fixnum の範囲だけ |
| 6 | 実行 | B | `undefined method 'split' for an instance of String` | `config.rb:137`（`@argv.shift.split("=", 2)`）。ほかに `config.rb:173`、`rom.rb:110`、`ppu.rb`・`cpu.rb` の最適化コア生成器 | 動く | 1 文字ずつの `while` に書き換えた |
| 7 | 実行 | B | `undefined method 'tr' for an instance of String` | `config.rb:126`（`find_option`）、`config.rb:203`（help） | 動く | `Config::Parser` を使わず、CRuby で同じ引数を解析させて得たオプションの Hash を `NES.new(hash)` に直接渡した（`Config#initialize` は Hash も受ける）。付録 A の `main.rb`。以降、コマンドラインの解析は経由しない |
| 8 | 実行 | B | `undefined method 'const_get' for module Optcarrot` | `driver.rb:45` `Optcarrot.const_get(klass)` | 動く | `klass == :Video ? Video : …` の三項演算子に |
| 9 | 実行 | B | `undefined method 'method' for class Optcarrot::CPU` | `cpu.rb:52`（`CPU.method(:poke_nop)`）。`method(:x)` の呼び出しは、最適化コア生成器を除いて 84 箇所（`cpu.rb`・`apu.rb`・`ppu.rb`・mapper が、メモリ読み書きのハンドラを `add_mappings` に渡す形。`@ram.method(:[]=)` も） | 動く（Method オブジェクト。`call` で呼ばれる） | 付録 B の shim: `Object#method(name)` が `lambda { \|*a\| o.__send__(name, *a) }` を返す（Method ではなく Proc） |
| 10 | 実行 | B | `undefined method 'fill' for an instance of Array` | `cpu.rb:80` `@ram.fill(0xff)` | 動く | shim（値 1 つだけの形） |
| 11 | 実行 | B | `undefined method 'compare_by_identity' for an instance of Hash` | `ppu.rb:198` `{}.compare_by_identity`（キーは `[0xff]*0x400` の 2 つのネームテーブル配列。値で比べると 2 つが同じキーになる） | 動く | 2 要素の配列にし、キーの配列が `@nmt_mem[0]` と `equal?` かどうかで 0 / 1 を引く（ppu.rb:198、`@lut_update[…]` の 3 箇所） |
| 12 | 実行 | B | `undefined method 'uniq!' for an instance of Array` | `ppu.rb:219` `a.uniq! {\|entry\| entry.object_id }`（ブロックつき） | 動く | shim（Hash に見たキーを入れる） |
| 13 | 実行 | IO | `uninitialized constant Optcarrot::ROM::File` | `rom.rb:37-39`（`File.basename`、`File.extname`、`File.binread`）。ほかに `rom.rb:131-140`（`File.readable?`、`File.binwrite`: バッテリーバックアップ。この ROM では `@battery` が偽で通らない）、`rom.rb:14`（zip の読み出し、`require "zlib"`）、`File.read`（`--load-*`） | 動く | ROM のバイト列（40976 バイト）を Array リテラル `OC_ROM_BYTES` として埋め込み、`basename` は文字列リテラルに。4 万要素の Array リテラルはコンパイルでき、動いた |
| 14 | 実行 | B | `undefined method 'slice!' for an instance of Array` | `rom.rb:76,79,82`（`buf.slice!(0, 16)` など） | 動く | shim（`self[s, n]`、`self[0, s] + self[s+n, size]` で `replace`） |
| 15 | 実行 | B | `undefined method 'bytes' for an instance of String` | `rom.rb:54` `"NES\x1a".bytes`（ほかに `rom.rb:39,133`） | 動く | `[78, 69, 83, 26]` と書いた |
| 16 | 実行 | B | `wrong number of arguments (given 3, expected 2)`（`Array#[]=`） | `rom.rb:85-86`、mapper（`mmc1.rb`・`uxrom.rb`・`cnrom.rb`・`mmc3.rb`）、`ppu.rb:671,677`（`@bg_pixels[@scroll_xfine, 8] = …`: 描画の内側）。`arr[start, len] = ary` の形 | 動く | `Array#aset_r(s, n, ary)` の shim を作り、11 箇所を書き換えた（`mmc3.rb` の入れ替えは多重代入なので一時変数に） |
| 17 | 実行 | B | `undefined method 'pack' for an instance of Array` | `nes.rb:71` `@ppu.output_pixels.pack("C*").sum`（checksum 自体）。ほかに `rom.rb:140`。**この例外は元の例外（#18）を隠して見えた**（`NES#run` の `ensure dispose` が投げ直した） | 動く | 画素を 1 つずつ足して mod 65536 に（`String#sum` の 16 ビットと同じ） |
| 18 | 実行 | B | `undefined method 'step' for an instance of Integer` | `ppu.rb:85-92`、`mmc3.rb`（ブロックなし = Enumerator を `add_mappings` に渡す）、`ppu.rb:953,975,1116,1194`（ブロックつき。`main_loop` の中） | 動く | shim（ブロックなしは Enumerator でなく Array を返す） |
| 19 | 実行 | 中核 | `uninitialized constant Optcarrot::PPU::Fiber` | `ppu.rb:879-912`: `PPU#run` が `Fiber.new { main_loop }` を作り `resume`、`wait_*` が `Fiber.yield`。`main_loop`（`ppu.rb:~920〜`）は `341.step(589, 8) do … wait_two_clocks … end` のようにブロックの入れ子の中から中断する | 動く | 局所的には避けられない。調べのためだけに、`PPU#run` が `main_loop` を 1 フレーム分走り切らせ、`Fiber.yield` を何もしない形にし、`wait_frame` の 2 回目に `@run = false` とした（CPU との交互実行が変わる）。**同じ編集を CRuby にも入れて `-f 180` が `checksum: 59662`**（元の CRuby と一致）。この ROM・180 フレームの範囲だけの一致で、一般に等価という意味ではない。その前に `PPU#run` を何もしない形にして（描画なし）CPU と APU だけを走らせた段階でも、garuby と CRuby で 5 フレームの `@clk_total` と `@_pc` が一致した |
| 20 | 実行 | B | `undefined method 'rotate!' for an instance of Array` | `ppu.rb:437,676`、`mmc1.rb`、`mmc3.rb` | 動く | shim（`replace(rotate(n))`） |

#20 の後で、garuby は 5 フレームで `checksum: 4096`、180 フレームで `checksum: 59662`（CRuby master と同じ値）を出して終わった（exit 0）。

- 180 フレーム: garuby は 2 回走らせて 36 s と 44.6 s（GC 8 回、割り当て 648455865 バイト、最後の GC 後の生存 62515732 バイト）。CRuby master（上の編集後のファイル）は 13 s。**どちらも負荷のある開発機での 1 回ずつの値で、比べるための値ではない**（時間は sp4 で取り直す。todo「計測」）。整数のビット演算を Ruby の shim（繰り返しと除算）にしているので、garuby の時間は組み込みの演算が入ったときの姿ではない（そのずれの大きさは測っていない）
- 2 分の制限に掛かったものは無かった。`GARUBY_GC_STRESS=1` では走らせていない

## 4. 分類ごとの数

止まった理由 20 個（現れた順の通し番号は上の表）:

| 分類 | 個数 | 番号 |
|---|---:|---|
| 言語の中核 | 2 | 3（定数への多重代入）、19（Fiber） |
| builtin | 14 | 5、6、7、8、9、10、11、12、14、15、16、17、18、20 |
| Float | 1 | 1 |
| Regexp | 2 | 2、4 |
| IO・ファイル | 1 | 13 |

個数は「止まった理由の数」で、不足する機能の大きさではない（#5 の整数のビット演算 7 つも 1、#2 の最適化コア生成器は Regexp 1 と数えている）。

### builtin（クラス・メソッド）

`current_goals.md` の決まりでは、Optcarrot に要る builtin は最小限として足してよく、Float・Regexp・IO の大半は lead が user に相談する。判断の材料として、観測したものを並べる。

| クラス | メソッド | 観測 |
|---|---|---|
| Integer | `&` `\|` `^` `~` `<<` `>>` `[]`（ビット参照）、`step`（ブロックあり・なし） | #5、#18。`respond_to?` でも無いことを確認 |
| Array | `fill`（値 1 つ）、`uniq!`（ブロックつき）、`slice!(start, len)`、`[]=(start, len, ary)`（3 引数）、`rotate!`、`pack("C*")` | #10、#12、#14、#16、#20、#17 |
| String | `split(str, limit)`、`tr`、`bytes`、`sum` | #6、#7、#15、#17。`respond_to?` で `chars` `unpack` `each_char` `%`（書式）`to_f` `=~` `sub` `gsub` なども無い（Optcarrot の主経路では呼ばれない） |
| Hash | `compare_by_identity` | #11 |
| Module | `const_get` | #8 |
| Object | `method`（`Method#call` の代わりに Proc でよさそうだが、`unbind` などは使われていない: 未確認） | #9。84 箇所 |

この run で通っていない（読まれていない）が、Optcarrot にある使い方（**推定**。実行していない）:

- mapper 0 以外の mapper（`mmc1.rb` `uxrom.rb` `cnrom.rb` `mmc3.rb`）: `flatten.each_slice(n).to_a`（ブロックなしの `each_slice` = Enumerator。README の「enumerators without a block」が未対応）、`Array#[]=` の範囲形など
- バッテリー（`File.readable?` `File.binread` `File.binwrite`）、zip（`Zlib::Inflate`）、`--opt` 系（Regexp と `eval`）、`--stackprof`（`require "stackprof"`）、`exit` / `abort`、`Integer()`
- Float: fps 表示（`"%.2f" % fps`、`Process.clock_gettime`）、`print_p95fps`、`Palette.defacto_palette` / `nestopia_palette`（`Complex.polar` まで使う）。`ruby-bench` の `benchmark.rb` は `--headless` で fps を使わないが、palette 生成は `Video#initialize` が呼ぶ（#1 の避け方では呼ばない形にした）

## 5. `require` / `require_relative` の観察（判断はしない）

Optcarrot での使われ方（観測）:

- `lib/optcarrot.rb` の先頭で `require_relative "optcarrot/nes"` など 9 つ。`cpu.rb`・`ppu.rb` はそれぞれ `require_relative "opt"`（同じファイルを 2 回: 2 回目は読み込み済みとして飛ばされる必要がある）
- `rom.rb:7-10` は**クラス本体の中**で `require_relative "mapper/mmc1"` など。読まれたファイルは `module Optcarrot; class MMC1 < ROM; MAPPER_DB[0x01] = self` で、`ROM` 自身と `MAPPER_DB` がその時点で定義済みである必要がある（読み込みの順序が意味を持つ）。まとめるスクリプトでは、これらを `rom.rb` の末尾に移して済ませた
- `driver.rb:43` は `require_relative "driver/#{ name }_#{ type }"`（実行時に決まる名前）。`name` が `:none` のときは呼ばれない。`name` が無い（driver の自動選択）ときは `rescue LoadError` で次の候補を試す作りなので、`require` は見つからないとき `LoadError` を投げる必要がある
- `rom.rb:13`（zip のとき）と `nes.rb:84`（`--stackprof` のとき）の `require "zlib"` / `require "stackprof"` は、メソッドの中の条件つき。標準添付 / gem の拡張ライブラリ
- パスは `require_relative` を書いたファイルの位置から決まる（`__FILE__` / `__dir__` 相当がファイルごとに要る）

garuby の側（読んだコードからの観察。**実行して確かめていない**）:

- `compile::compile(prelude, script, file)`（`compile.rs:126`）は、prelude と script の 2 つの構文木から 1 つの `Program`（関数表・キャッシュ数・文字列表・`mains`・`files`）を作る。ファイルの数は固定で、実行中に `Program` へファイルを足す口は見ていない
- 未対応の構文が 1 つあるとファイル全体が実行されない（`docs/coverage.md`）。`require` で読むファイルにも同じ性質が及ぶ: 読み込み時にコンパイルエラーになるなら、そこまでの実行結果は出ている（ファイルの単位は小さくなる）が、事前にまとめてコンパイルする作りだと、`require` 先の未対応構文でスクリプト全体が実行前に止まる
- 実行時に決まる名前（`driver/#{name}_#{type}`）は、事前に全ファイルを数え上げる作りでは扱えない。条件つきの `require`（zlib・stackprof）も、読まれなければコンパイルされない形の方が実際の挙動に近い
- 「まとめて 1 ファイルにする」やり方（この調べで使った）は、`__FILE__` / `__dir__` / backtrace のファイル名・行番号、`require` の戻り値と重複読み込みの扱い、`LoadError`、クラス本体の中の `require_relative`（字下げされたもの。位置を変える必要があった）を保てない
- GC の rooting・Fiber 相当の呼び出し構造（control frame stack）・メソッド / 定数 / キャッシュの表が、実行時に読んだコードによって伸びうるかは、確かめていない

## 6. 確かめたことと確かめていないこと

確かめた（実行した）:

- CRuby master で、bin/optcarrot（`-f 180`、`-f 5`）と、まとめたファイル（`-f 5`）が動く。`-f 180` の checksum は 59662（元の bin/optcarrot）
- 付録 B の Integer の shim は、CRuby で本物の演算子と比べて一致した（19 値の全組み合わせの `& | ^`、`~`、`<< >>`（シフト量 0 1 3 8 15 20）、`[]`（0 1 2 7 15））
- 上の 20 個は、すべて garuby の出力のメッセージ（compile のものは `file:line: not supported yet: …`）として観測した
- #20 の後、garuby が `-f 5` で `checksum: 4096`（1 回）、`-f 180` で `checksum: 59662`（2 回、同じ値）を出して exit 0。`-f 180` の checksum は元の CRuby の出力と同じ
- `respond_to?` による、各クラスのメソッドの有無（表の「観測」欄）。Integer / Array / Hash / String / Object / Class

確かめていない:

- 避け方を入れない状態での、各止まりどころの先（例: #19 の Fiber を本物に直したときの CPU と PPU の交互実行）。#19 は、CRuby で同じ編集をして checksum が揃うことだけを確かめた
- GC stress（`GARUBY_GC_STRESS=1`）、sp4 での時間
- mapper 0 以外、`--opt`、バッテリー、zip、`Float` を使う経路（palette・fps）。上の「推定」
- shim は Fixnum の範囲だけ（Bignum は garuby に無いので、`2 ** 62` 以上で壊れる）。Optcarrot の値は 32 ビットまでのはず（`FOREVER_CLOCK = 0xffffffff`、`0x7fffffff` まで）だが、全経路は確かめていない
- 「止まる理由」の数え方: 1 つの理由に複数の箇所がある場合は 1 つに数えた（例: #1 の Float は 5 箇所）。同じ理由を別の箇所で数え直したのは #2 と #4（Regexp。どちらも compile で、箇所が離れているので分けた）

## 付録 A: まとめるスクリプトと起動

scratch（リポジトリには置かない）の `bundle.rb`。`require_relative "x"`（1 行だけの）を中身で置き換える。字下げされたものは、そのファイルの直後に出す（クラス本体の中のため）。

```ruby
ROOT = "/home/ko1/ruby/var/ruby-bench/benchmarks/optcarrot"
$seen = {}
def inline(path)
  return "" if $seen[path]
  $seen[path] = true
  out = +""
  hoist = +""
  File.read(path).each_line do |line|
    if line =~ /\A(\s*)require_relative\s+"([^"#]+)"\s*\z/
      indent, rel = $1, $2
      target = File.expand_path(rel + ".rb", File.dirname(path))
      if indent.empty?
        out << "# --- bundled: #{rel}\n" << inline(target)
      else
        hoist << "# --- bundled (hoisted): #{rel}\n" << inline(target)
      end
    else
      out << line
    end
  end
  out << "\n" << hoist
end
puts inline("#{ROOT}/lib/optcarrot.rb")
puts "Optcarrot::NES.new([\"--benchmark\", \"-f\", \"#{ARGV[0] || 5}\", \"#{ROOT}/examples/Lan_Master.nes\"]).run"
```

#7 以降の `main.rb`（最後の 1 行。`-f 180` のときは `frames: 180`）:

```ruby
Optcarrot::NES.new({opt_ppu: nil, opt_cpu: nil, sprite_limit: false, frames: 5, audio_sample_rate: 44100, audio_bit_depth: 16, nestopia_palette: false, video_output: "video.EXT", audio_output: "audio.wav", show_fps: true, print_fps: true, print_p95fps: false, print_fps_history: false, print_video_checksum: true, stackprof_mode: nil, stackprof_output: "stackprof-MODE.dump", loglevel: 1, video: :none, audio: :none, input: :none, romfile: ".../examples/Lan_Master.nes"}).run
```

（この Hash は、CRuby で `Optcarrot::Config::Parser.new(["--benchmark", "-f", "5", ROM]).options` を出して得たもの。）

shim は 1 行目に `; ` でつないで差し込み（行番号を保つ）、`body.rb`（上の編集を入れたまとめファイル）の後に `main.rb` を付けて `oc.rb` とした。

## 付録 B: shim（Ruby で書いた。garuby に無い builtin の代わり。解決策ではない）

```ruby
class Integer
  def &(o)
    a = self; b = o; r = 0; m = 1
    while true
      return r if a == 0 || b == 0
      return r + b * m if a == -1
      return r + a * m if b == -1
      r += m if a % 2 == 1 && b % 2 == 1
      a = a / 2; b = b / 2; m = m * 2
    end
  end
  def |(o)
    a = self; b = o; r = 0; m = 1
    while true
      return r + b * m if a == 0
      return r + a * m if b == 0
      return r - m if a == -1 || b == -1
      r += m if a % 2 == 1 || b % 2 == 1
      a = a / 2; b = b / 2; m = m * 2
    end
  end
  def ^(o)
    a = self; b = o; r = 0; m = 1
    while true
      return r + b * m if a == 0
      return r + a * m if b == 0
      return r + (-b - 1) * m if a == -1
      return r + (-a - 1) * m if b == -1
      r += m if a % 2 != b % 2
      a = a / 2; b = b / 2; m = m * 2
    end
  end
  def ~; -self - 1; end
  def <<(n); return self >> (-n) if n < 0; self * (2 ** n); end
  def >>(n); return self << (-n) if n < 0; self / (2 ** n); end
  def [](i); (self >> i) % 2; end
  def step(lim, st)
    unless block_given?
      res = []; i = self
      while i <= lim; res << i; i += st; end
      return res
    end
    i = self
    while i <= lim; yield i; i += st; end
    self
  end
end
class Object
  def method(name); o = self; lambda { |*a| o.__send__(name, *a) }; end
end
class Array
  def fill(v); i = 0; n = size; while i < n; self[i] = v; i += 1; end; self; end
  def uniq!
    seen = {}; res = []
    each { |x| k = yield(x); unless seen.key?(k); seen[k] = true; res << x; end }
    changed = res.size != size
    replace(res)
    changed ? self : nil
  end
  def slice!(s, n); r = self[s, n]; head = self[0, s]; tail = self[s + n, size]; replace(head + tail); r; end
  def aset_r(s, n, ary); i = 0; while i < n; self[s + i] = ary[i]; i += 1; end; self; end
  def rotate!(n); replace(rotate(n)); end
end
OC_ROM_BYTES = [ ... Lan_Master.nes の 40976 バイト ... ]
```

まとめたファイルへの編集（避け方）は、表の #1〜#4、#6〜#8、#11、#13、#15〜#17、#19 に書いた。
