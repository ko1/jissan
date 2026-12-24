# railsbench までの計画

目標: ruby-bench の railsbench（Rails 8.1.4.1 + sqlite3）が garuby で CRuby と同じ応答を返すこと。
調査の数字と道具は `~/ruby/src/trials/2026-12-24-garuby-rails-gap/`（2026-12-24、garuby ce1fe7c、CRuby 4.0.10）。大きさは見積もり。

## いまの位置

足りないものを Ruby の当て木で補うと、起動して全 102 route の応答が CRuby と一致する（plain と `--jit`）。
当て木には偽物（暗号、録った SQL と YAML の答え、近似の正規表現、何もしない encoding と Thread）が入っている。
**偽物が 1 つでも残る間は「動いた」と書かない。** 一覧は trials の `tables/shims.md`。

- 読まれる `.rb` は 1,804 本・34.9 万行。全部コンパイルできる（構文の不足は無い）
- 使われる組み込みは 625 method。garuby に無いのは 73（IO 13・Pathname 8・Module 7・Dir 5 ほか）。bundler を通すと 87
- 名前があっても足りないもの: 正規表現 1,078 個のうち 63 個がコンパイルできない、定数 46 個、ruby2_keywords、include の hook
- 本物の Thread は、接続プールの見回り 1 本だけが起動時に作られる。リクエスト中は Mutex・Monitor・ConditionVariable#signal だけ
- `refine` / `using` は Rails の側では 0 回。標準ライブラリの openssl 4.1 が 1 か所で使う

## 束

| 束 | 中身 | 大きさ | 中核 | 先に要るもの | 途中の目標 |
|---|---|---|---|---|---|
| 1A〜C | autoload・const_added、include の hook、Module のサブクラス、ruby2_keywords | M | はい | ref-1 の merge | `repro/core1.rb` |
| 1D | File / Dir / IO、定数、小さい method | M | いいえ | | `repro/file1.rb`、logger・rack が読める |
| 2 | encoding の残り: byte の IO と unpack、UTF-16LE / BE への変換、`encode(xml:)`、urandom | M | String | enc-1 | tzinfo の全時間帯が読める、mail・marcel |
| 3 | 正規表現の本物（後読み・atomic・possessive・`\G`・`\k`・`\g`・`&&`・`\p{}`、step の上限なし） | L | いいえ | encoding の形 | `tables/regexps.txt` の 1,078 個が CRuby と同じ可否、uri・erubi・liquid |
| 4A | OpenSSL（22 method）と Digest（5）、`cgi/escape`・`erb/escape` | M | いいえ | 2 | 暗号化 cookie を CRuby と相互に読める |
| 4B | sqlite3（17 method。gem の C の 54 の残りも） | M | いいえ | 2 | ActiveRecord の 1 query |
| 4C・D | psych（libyaml）、json の generator と parser | M | いいえ | 2 | psych-load・ruby-json |
| 5 | Pathname、date・bigdecimal、nokogiri ほかの骨組み | M | いいえ | 1 | `require "rails"` |
| 6 | Thread（Fiber の上に 1 本ずつ）・Queue・thread variable・Fiber storage、WeakKeyMap と finalizer | L | はい | int-1 | concurrent-ruby、見回りの Thread が実際に回る |
| 7 | つなぐ: 当て木を全部外す、rubygems / bundler、prism の gem、Marshal | M〜L | いいえ | 全部 | 手を加えない `benchmark.rb` |

- 並べられるもの: 1D・3・4A〜4D・5 は互いに別の file。4 は 2 が入る前でも、ASCII の範囲で書き始められる
- 中核（VM・GC・JIT）に触るのは 1A〜C・6 と、2 の String。同時に 1 本
- 順番の考え: 1 が全部の入り口。**3 がいちばん大きい**ので早く始める。6 は最後の方でよい

## 途中の目標

1. `require "active_support/all"`
2. rack の hello（Rack::MockRequest）
3. ActiveRecord の 1 query（本物の sqlite3）
4. Rails の 1 リクエスト
5. 全 102 route が CRuby と同じ応答（当て木なし、cookie と etag も中身を検査）
6. 手を加えない railsbench を `run_benchmarks.rb` から

## C 拡張（案。方式は user に確認中）

使う分だけ、Rust から C のライブラリを直接呼ぶ。理由:
- 実際に呼ばれる拡張の method は約 70。C API の互換層にすると、読み込まれる 24 個の拡張が使う `rb_*` ほかの関数は合わせて 487
- 互換層には handle と pin（参照がアドレスで、GC が動かすため）、可変長引数と longjmp の C の層が要る。koruby の互換層は C で 3,914 行 + ヘッダ 1,362 行
- 重い仕事（SQL・暗号・YAML）は CRuby と同じ C のライブラリがするので、比べ方としても公平。sqlite3 は gem と同じ 3.50.3 を使う（system のものは 3.46.1）
- `unsafe` は 100 前後増える見積もり（いまの出現は 99）。ライブラリごとに 1 module に閉じ込める
- 失うもの: 任意の gem の拡張は動かない（ruby-bench では nokogiri・liquid-c・graphql-native・yajl など）。要るときに互換層を考える

## 関門の段の候補: shimgate

`shimgate/run.sh <garuby> <scratch> [リクエスト数]` は、当て木つきの railsbench の応答 5,663 行を CRuby と比べ、1 行と終了コードを返す（開発機で 9〜15 秒。GC stress は 400 秒でも終わらず使えない）。
3,943 個の関数がコンパイルされる、いちばん大きい JIT の試験でもある。
- `tools/gate.sh` に入れるなら、当て木が trials にある間は path を引数で受ける形にする（`--shimgate PATH`。無ければその段を飛ばし、飛ばしたと書く）
- 案: jit の段に `GARUBY_JIT=1` 500 リクエスト、full の段に plain・`GARUBY_NO_OPT=1`・閾値 1・exit stress
- 見えないもの: 伏せた header（etag・cookie・request id・csrf）と、偽物の中身
- 前提: 4.0.10 と 4.0.2 の rbenv の gem。別の機械では動かない

## ruby-bench のほかのプログラム

79 本を 1 回ずつ流して（1 反復、結果の要約だけを比較）: 同じ 39、止まる 23、この機械で CRuby の側も動かせず比べられない 17。
止まる理由は json（束 4）・date（5）・autoload（1A）・`File.open`（1D）・Marshal（7）・`Regexp.union`（1D）が大半。表は `tables/ruby-bench-ce1fe7c.tsv`。
