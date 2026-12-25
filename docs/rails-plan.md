# railsbench までの計画

目標: ruby-bench の railsbench（Rails 8.1.4.1 + sqlite3）が garuby で CRuby と同じ応答を返すこと。
調査の数字と道具は `~/ruby/src/trials/2026-12-24-garuby-rails-gap/`（2026-12-24、garuby ce1fe7c、CRuby 4.0.10）。大きさは見積もり。

束に入る前に [koruby-lessons.md](koruby-lessons.md)（koruby がどう解き、どこでつまずいたか）を読む。

## いまの位置

足りないものを Ruby の当て木で補うと、起動して全 102 route の応答が CRuby と一致する（plain と `--jit`）。
当て木には偽物（暗号、録った SQL と YAML の答え、近似の正規表現、何もしない encoding と Thread）が入っている。
**偽物が 1 つでも残る間は「動いた」と書かない。** 一覧は trials の `tables/shims.md`。

- 読まれる `.rb` は 1,804 本・34.9 万行。全部コンパイルできる（構文の不足は無い）
- 使われる組み込みは 625 method。garuby に無いのは 73（IO 13・Pathname 8・Module 7・Dir 5 ほか）。bundler を通すと 87
- 名前があっても足りないもの: 定数 46 個、ruby2_keywords、include の hook
- 本物の Thread は、接続プールの見回り 1 本だけが起動時に作られる。リクエスト中は Mutex・Monitor・ConditionVariable#signal だけ
- `refine` / `using` は Rails の側では 0 回。標準ライブラリの openssl 4.1 が 1 か所で使う

## 束

| 束 | 中身 | 大きさ | 中核 | 先に要るもの | 途中の目標 |
|---|---|---|---|---|---|
| 1A〜C（済み、rails-1c） | autoload・const_added、include の hook、Module のサブクラス、ruby2_keywords | M | はい | ref-1 の merge | `repro/core1.rb` |
| 1D | File / Dir / IO、定数、小さい method。**できた**（io-2、docs/io.md）: 束 D の当て木を外した `explore/shim-io2.rb` で railsbench の 100 リクエストが CRuby と同じ。1A〜1D・C 拡張・正規表現の当て木を全部外した `explore/shim-1abcd-re.rb`（残り 85 行: Thread・Pathname・Ractor・`GC.stat` など）でも、素と `--jit` で同じ | M | いいえ | | `repro/file1.rb`、logger・rack が読める |
| 2 | encoding の残り: byte の IO と unpack、UTF-16LE / BE への変換、`encode(xml:)`、urandom | M | String | enc-1 | tzinfo の全時間帯が読める、mail・marcel |
| 3 **済み**（re-1 12-24、[regexp.md](regexp.md)） | 正規表現の本物（後読み・atomic・possessive・`\G`・`\k`・`\g`・`&&`・`\p{}`、step の上限なし） | L | いいえ | encoding の形 | `tables/regexps.txt` の 1,078 個が CRuby と同じ結果（19 個ずつの文字列で 22,210 行）。shimgate は正規表現の当て木なしで通る。uri は autoload（1A）待ち |
| 4a | C API の互換層、段 1: 仕組み（handle・pin・例外・`.garuby.so` の build と `require`）と、最初の拡張の racc（cparse）・json | L | はい（GC の root） | | 試験用の拡張が CRuby と同じ出力、ruby-json |
| 4b | 段 2: sqlite3・bigdecimal・digest・psych・date・openssl・`cgi/escape`・`erb/escape` | L | いいえ | 4a、文字列の中身は 2、openssl は 1D の IO | ActiveRecord の 1 query、暗号化 cookie を CRuby と相互に読める |
| 4c | 段 3: nokogiri・etc・zlib・io/console・io/nonblock・socket | M〜L | いいえ | 4b、1D | `require "rails"` が骨組みなしで通る |
| 5 | Pathname（CRuby のものも大半が Ruby）。**できた**（path-1、2026-12-25: `pathname_builtin.rb` は CRuby の file そのまま + C の部分を Ruby で、`explore/shim-path1.rb` で shimgate が一致） | S | いいえ | 1D | `repro` に足す |
| 6 | Thread（Fiber の上に 1 本ずつ、blop の scheduler）・Queue・thread variable・Fiber storage、WeakKeyMap と finalizer | L | はい | int-1 | concurrent-ruby、見回りの Thread が実際に回る |
| 7 | つなぐ: 当て木を全部外す、rubygems / bundler、prism の gem、Marshal | M〜L | いいえ | 全部 | 手を加えない `benchmark.rb` |

- 並べられるもの: 1D・3・4b の拡張どうし・5 は互いに別の file。4a は 2 が入る前でも、ASCII の範囲で始められる
- 中核（VM・GC・JIT）に触るのは 1A〜C・4a・6 と、2 の String。同時に 1 本
- 順番の考え: 1 が全部の入り口。**3 と 4 が大きい**ので早く始める。6 は最後の方でよい

## 途中の目標

1. `require "active_support/all"`
2. rack の hello（Rack::MockRequest）
3. ActiveRecord の 1 query（本物の sqlite3）
4. Rails の 1 リクエスト
5. 全 102 route が CRuby と同じ応答（当て木なし、cookie と etag も中身を検査）
6. 手を加えない railsbench を `run_benchmarks.rb` から

## user の決定（2026-12-24）

- **C 拡張は、CRuby の C API の互換層で動かす。** user「B いきましょう　koruby と同じ感じでいいかな」。この調査のおすすめ（使う分だけ Rust から C のライブラリを直接呼ぶ）は採らなかった
- **`RUBY_ENGINE` は `"ruby"`**（koruby と同じ、と lead が受け取って user に伝えた）。`RUBY_DESCRIPTION` に garuby を残す。`"garuby"` のままだと concurrent-ruby が別の Map を選び、ActiveSupport の起動中に ThreadError になる。rails-1d が入れる

- **待つ操作（blocking operation）は、koruby の blop の抽象化を使う**（user「blocking operation は koruby の blop 抽象化を使ってください」）。待つのは `blop_wait` 1 か所、眠るのは engine の pump 1 か所。IO（1D）・`sleep`・子 process・select・C 拡張の待ちを載せ、Thread（6）はその上に作る。手本: koruby `docs/io_design.md`、Rust に移した先例は saruby の `blop.rs`

## C 拡張: C API の互換層

拡張の C を、garuby の `ruby.h` で build し直した `.garuby.so` を読む（koruby の `.kompat.so` とは ABI が違う。docs/cext.md 6）。拡張に渡す `VALUE` は動かない handle で、GC が中の参照を書き換える。
手本は koruby（`~/ruby/astro/sample/koruby/docs/c_ext_api_design.md`、`builtins/cext.c` 3,914 行 + ヘッダ 1,362 行、C）。gem の C と、その先のライブラリは CRuby と同じものなので、同じ仕事を比べられる。

railsbench が読む拡張は 24 個で、要る C API は合わせて 487 関数。次の順に足すと、増える数は（累計、`tables/capi-cumulative.tsv`）:
cparse 41 → json 127 → sqlite3 157 → bigdecimal 204 → digest 216 → psych 223 → date 256 → openssl 304 → cgi・erb の escape 312 → nokogiri 334 → etc 342 → zlib 377 → io/console 402 → io/nonblock 403 → socket 454。
数は import しているシンボルで、ヘッダの inline 関数とマクロ（`RSTRING_PTR` ほか）は入っていない。

気をつけること:
- **strscan を最初の拡張に選ばない。** Onigmo の構造体を直接使う（`onig_*` 9 個）ので、koruby でも build できず、代わりの Ruby を使っている。garuby は strscan・stringio・monitor を自前で持つので、この 3 つは互換層に載せない
- 可変長引数の関数（`rb_raise`・`rb_funcall`・`rb_sprintf`）は安定版の Rust では定義できず、C の層が要る。例外の longjmp は Rust のフレームをまたがせない
- Fiber の切り替えと Thread（束 6）では、拡張のフレームと jmp_buf の列も入れ替える（koruby の未解決の点）
- openssl は IO（`rb_io_descriptor` ほか、1D の IO object）と `rb_thread_call_without_gvl` を使う
- `unsafe` は互換層の module に閉じ込め、docs/unsafe.md に書く。数の見積もりは、段 1 の実績で出す
- 使われる method は約 70（`tables/needs.tsv`）。gem の拡張は丸ごと build するので、確かめる範囲を決めるのに使う

段 3 までの間は、nokogiri・zlib・socket・etc・io/console・io/nonblock を骨組み（クラスと定数だけ、呼ぶと例外）で置く。CRuby の実行では nokogiri が起動中に 2 method、etc が 1 回呼ばれるだけで、残りは呼ばれない。

## 関門の段の候補: shimgate

`shimgate/run.sh <garuby> <scratch> [リクエスト数]` は、当て木つきの railsbench の応答 5,663 行を CRuby と比べ、1 行と終了コードを返す（開発機で 9〜15 秒。GC stress は 400 秒でも終わらず使えない）。
3,943 個の関数がコンパイルされる、いちばん大きい JIT の試験でもある。
- `tools/gate.sh` に入れるなら、当て木が trials にある間は path を引数で受ける形にする（`--shimgate PATH`。無ければその段を飛ばし、飛ばしたと書く）
- 案: jit の段に `GARUBY_JIT=1` 500 リクエスト、full の段に plain・`GARUBY_NO_OPT=1`・閾値 1・exit stress
- 見えないもの: 伏せた header（etag・cookie・request id・csrf）と、偽物の中身
- 前提: 4.0.10 と 4.0.2 の rbenv の gem。別の機械では動かない

## ruby-bench のほかのプログラム

79 本を 1 回ずつ流して（1 反復、結果の要約だけを比較）: 同じ 39、止まる 23、この機械で CRuby の側も動かせず比べられない 17。
止まる理由は json（束 4a）・date（4b）・autoload（1A）・`File.open`（1D）・Marshal（7）・`Regexp.union`（1D）が大半。表は `tables/ruby-bench-ce1fe7c.tsv`。
