# koruby の知見（作る前に読む）

user 2026-12-25「koruby どうしたか知見を活かしてね」。koruby（`~/ruby/astro/sample/koruby`、C、moving GC、AOT / PGO）は railsbench を先に動かしている。
束に入る前に、同じ所を koruby がどう解き、どこでつまずいたかをここと出典で見る。数字は koruby のもの（garuby で同じとは限らない）。写すのは考えで、コードではない。

## IO・待ち（1D、4c の socket）— `docs/io_design.md`

- 双方向の popen は pipe でなく `socketpair` で作る。`close_write` は socket なら `shutdown(2)` もしないと、相手に EOF が届かず待ち合う
- read で待つ前に、自分の書き込みバッファを flush する
- `IO.copy_stream` は `read(n)` でなく `readpartial`（揃うまで待つと対話の pipe が進まない）
- `IO#close` は、その fd で待っている blop を `-EBADF` で起こす（IOError: stream closed in another thread）

## Thread（6）— `docs/io_design.md` の cancel と「Phase 1 の宣言事項」

- 完了と cancel が重なったら、完了が勝つ。割り込みは直後の検査で配る
- kill は普通の例外にしない（rescue できず、ensure は走る）
- pump が眠っている間の signal は、常に登録した eventfd で起こす
- `blop_wait` は GC が起きうる所。待っている間の buffer は動かない領域に置く
- blocking な C の関数を逃がす worker の中では、VM と Ruby の値に触らない
- koruby の Thread は計算だけの Thread が他を止める。garuby は loop の終わりの poll（int-1）で時間切れの切り替えができるはずなので、この制約は引き継がない

## C 拡張（4a〜4c）— `docs/c_ext_api_design.md` 9、ideas `koruby-cext-call-boundary`・`koruby-cext-class-perm-handle`

- railsbench 1 反復で、拡張の呼び出し 103,490 回・handle に包む 393,802 回（即値を除く）。1 回の呼び出しの固定費は CRuby より約 550 命令多い
- 包むものの 25.7 % は約 235 個の Class・Module・Encoding。**ずっと有効な handle を持たせる**（表を引かない）
- 28 % は、そのフレームがもう持っている handle の持ち直し。44 % は別の呼び出しでの包み直しで、長く生きる受け手（Statement・Digest・Cipher）が多い
- json の `generate` は 1 回に 37 回包む

## 正規表現（3）— ideas `koruby-regex-compile-cache-1024`・`koruby-regex-cache-2way`

- 実行時に作る Regexp の compile の結果を覚える。小さな表では Rails の数に足りなかった

## 速さ（railsbench が動いてから）— trials `2026-10-04-koruby-railsbench-blunder-hunt`、`docs/optimizations.md`

ここにある数は railsbench で見つかったもの。入れるかどうかは [current_goals.md](current_goals.md) の「特定のベンチマークだけに合わせた調整はしない」で決める。

**先に数を突き合わせる。** 1 反復で CRuby は例外 0・eval 0・class の生成 0・割り当て 173 万。koruby は割り当て 319 万（Array 2.6 倍・String 1.9 倍）だった。見つかった取りこぼし:

- `instance_exec` / `instance_eval` が、入るたびに受け手の singleton class を作る（def まで作らない）
- 「どこかの class が `to_s` を定義したら遅い道」のような広すぎる印。Rails では必ず立つので、class ごとに見る
- 引数つきの `super(x)` が毎回 Array を作る
- Hash literal `{a: v}` が鍵を毎回探す（違う Symbol だけなら探さない）
- キーワード引数を結ぶたびの余分な仕事
- 弱い表を、minor GC のたびに全部歩く（minor の時間の 68〜72 %）
- Rails の起動後のメモリが CRuby の 2.6 倍。巨大な定数の配列（mail の表）を要素ごとの命令で持つため。全部が定数の配列は 1 つの凍結した配列にする
- `get_header` など、String の鍵で大きな Hash を引く所

道具: `callkinds.rb` + `mb.sh`（53 種の操作の 1 回あたりの命令数。どの取りこぼしもこれで決まった）、`rb_typecount.rb`（型ごとの割り当て）。

## 計測と環境でつまずいたこと

- railsbench は、速さだけを測っていると中身が違っても気付かない。応答を CRuby と比べる（garuby は shimgate）
- 時間は負荷で大きく揺れる。命令数で前後を比べ、時間は sp4
- ASLR のある拡張の番地を集計の鍵に入れると、2 回の走行の引き算が合わない
- 木の外に写した binary が標準ライブラリを見つけられず、終了コード 1 の走行を数えてしまった
