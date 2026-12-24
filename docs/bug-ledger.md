# 見つかった誤りの台帳（2026-12-22〜24）

JIT・GC・言語の誤りを 1 行ずつ: 何が起きたか、何が見つけたか、どの試験をすり抜けていたか、今は何が守るか。
試験の全体は [tests.md](tests.md)。そこの「どの試験がどの種類に強いか」は、この表から数えたもの。

- 元にした記録: `~/ruby/src/trials/2026-12-22-garuby-jit-teams/`（`TEAMS.md`・`gates/`・`handoff/`）、[jit.md](jit.md)、[jit-opt.md](jit-opt.md)、[jit-inline.md](jit-inline.md)、[gc.md](gc.md)、git log。
- 「すり抜けた」は、その誤りがある版で実際に流れていて、差を出さなかったと記録から言える試験だけを書いた。言えないものは「記録なし」。
- `tests/rb` は `crates/garuby/tests/rb/`、`t/hand` は `~/ruby/rubyharness/t/hand/`（どちらもファイル名の `.rb` は省いた）。
- 速さだけの問題（命令数の増え、機械語にならなかった関数）は載せていない。
- 新しい誤りを直したら、ここに 1 行足す。

## JIT（`--jit` のときだけ結果が違う・落ちる）

| 何が起きたか（actual / expected） | 原因の種類 | 見つけたもの | すり抜けた試験 | 今守るもの | 直し |
|---|---|---|---|---|---|
| `opt_*` の右辺の literal の代わりに、同じレジスタの古い定数を使う（`29` / TypeError） | 値の置き場 | fuzzer（jitfuzz seed 126、`jit`） | cargo test、make test（素・`JIT=1`・STRESS・exit stress） | tests/rb `jit_interp_op_stale_const`、t/hand `garuby_jit_op_after_literal_1224` | 2fd8c89 |
| GC stress と閾値 1 で panic（index out of bounds） | GC の root の範囲（古い `sp`） | fuzzer（seed 71122・81034、`jit1-gc`） | 同上 | tests/rb `jit_gc_stale_root_after_unwind`、t/hand `garuby_jit_unwind_then_gc_1224` | ff852b1 |
| 結果を読まない Fixnum の `/`・`%` が消えて、例外が出ない（なし / ZeroDivisionError） | 最適化の pass（副作用のある命令を消した） | fuzzer（seed 700155 ほか 8）。**merge の後** | cargo test、`make test JIT=1`、mutation 12 件 | tests/rb `jit_opt`、pass の単体テスト、t/hand `garuby_jit_unread_division_1224` | 180866e |
| `alias_method` した名前を再定義・削除しても、古い本体を呼び続ける | 無効化の漏れ | fuzzer（seed 130061） | cargo test、make test の 7 構成、jitfuzz 600001〜601000 | tests/rb `jit_alias_redef`、t/hand `garuby_jit_alias_redefined_1224` | 9ab97de |
| `begin` の中の `yield` が例外で抜けると、handler だけが読む値が古い（`nil` / `77`） | exit の書き戻し（handler の読み） | review（`handoff/rev-heap/try_yield*.rb`） | cargo test、make test、jitfuzz（文法にこの形が無かった） | tests/rb `jit_try_yield`、t/hand `garuby_jit_handler_only_locals_1224`、jitfuzz の `st_tryyield` | a475e3c |
| `attr_*` だけのループで、その method を変えても古い値を読む | 無効化の漏れ | review（`rev-heap/attronly*.rb`） | 同上 | tests/rb `jit_attr_only`、t/hand `garuby_jit_attr_redefined_in_loop_1224`、jitfuzz の `attr_driver` | 7274d4e |
| 実行中の `self` に特異クラスができても、元のクラスの method を呼ぶ（`11` / `12`） | 無効化の漏れ | review（`rev-heap/selfclass*.rb`） | 同上 | tests/rb `jit_self_singleton`、t/hand `garuby_jit_self_gets_singleton_1224`、jitfuzz の `self_driver` | 8521212 |
| `begin` の中の `send(:sym)` で、handler だけが読む値が古い（`nil` / `11`）。merge の前 | exit の書き戻し（上の `yield` と同じ形） | 手（`yield` を直した agent が、同じ形を別の branch で探した） | その branch の監査・mutation・jitfuzz | tests/rb `jit_send_symbol`（25 組目）、jitfuzz の `dispatch` | 7bf8629 の branch の中、merge 46eb070 |
| `Class#new` の行が backtrace からいつも消える。merge の前 | 省いた frame の見え方 | review | 記録なし | tests/rb `jit_new_backtrace`、t/hand `garuby_class_new_frame_1224` | d907d22 |
| `s.equal?(s.to_f)` が `false`（`true`）。merge の前 | 1 つの double から Float を 2 個作る | 手（manager の監査） | その時点のテスト | tests/rb `jit_known_sends`、t/hand `garuby_jit_float_same_object_1224`、jitfuzz の `__ftf` | 975e2cd |
| ループの中で入れた literal を、ループの後で読むと古い | exit の書き戻し（OSR の body） | fuzzer（seed 1300218、`jit` = 閾値 30 と `jit3`） | cargo test、`make test JIT=1`（閾値 1）、それまでの jitfuzz 1 万本余り、review 2 本 | `GARUBY_JIT_CHECK=1`、tests/rb `jit_loop_leaves_const`、t/hand `garuby_loop_exit_literal_1224`、jitfuzz の `after_loop` | 8b2ce1f |
| Bignum の `self` の `times` を展開した形の誤り。merge の前 | 前提の型の見落とし | review（実装を読む側） | その branch のテスト・mutation | t/hand `garuby_times_bignum_self_1224` | branch の中、merge ea1eb91 |

## GC（動いた後の古い参照）

release build では、古い参照は黙って別のメモリを読む。だから普通の試験では「たまたま合う」。

| 何が起きたか | 見つけたもの | すり抜けた試験 | 今守るもの | 直し |
|---|---|---|---|---|
| `Array#sample` / `shuffle`、`min` / `max` / `minmax`、`Range#min` / `max`、`Float#**`、`$0 =` / `$. =` が、呼び出しをまたいで受け手や引数を持つ | `make test STRESS=1` + `GARUBY_GC_BACKING=fresh-ranges`（WHOLE_CRASH 31 本） | 前の heap での STRESS（handle だったので隠れていた。`sample` の 1 本だけは前から WHOLE_CRASH に出ていた） | 同じ組、t/hand の該当 file | b9d271f |
| `to_h` の block、`Integer#chr` | `GARUBY_GC_STRESS_CALLS`（検査 build） | STRESS + fresh-ranges の全体 | tests/rb `gc_root_conv` | c335392・a4c0fe3 |
| `String#[]`（Range）、`String.try_convert`、`sprintf` の `*`、`Module#const_set`、Struct の `keyword_init` | 手（`gc_audit.rb` の一覧からコードを読んだ） | 同上 | tests/rb `gc_root_conv`（`keyword_init` は再現が作れず、テスト無し） | c335392 |
| `Module#const_get`（deprecated な定数）、`Random.rand` | 手（コードを読んだ） | 同上と、上の監査の 1 回目 | tests/rb `gc_root_builtins` | 8677ae0 |
| 与えられていない引数を読む builtin 12（`Array#[]`・`fetch`・`insert`、`String#center`・`ljust`・`rjust`・`byteslice`・`match` ほか） | 広げた `GARUBY_GC_STRESS_CALLS` で 2、`Vm::arg` の assert で残り | STRESS のどの組も。読む監査も（変数ではないので一覧に出ない） | tests/rb `gc_root_tools`、検査 build の assert | 8d114e3 |
| `Thread#[]=` の返す値 | 広げた `GARUBY_GC_STRESS_CALLS` | 同上 | 検査 build でだけ見える | d0c962a |

## 言語・組み込み（`--jit` と関係ない）

まとまりごとに 1 行。1 件ずつの actual / expected は出典にある。

| 何が起きたか | 見つけたもの | すり抜けた試験 | 今守るもの | 直し・状態 |
|---|---|---|---|---|
| CRuby と違う 25 件（Integer / Float の変換・丸め・文面ほか、`tools/jitfuzz/found/interp_vs_cruby.rb`） | fuzzer（`interp`、6,053 本中 181 本） | tests/rb。rubyharness は差を出していたかもしれない（FAIL が約 48 万行あり、見分けていない） | tests/rb `interp_numeric_edges` ほか | 21 件は 06a57df・6fce2e4・ad96bba、残りは後の束 |
| focused な program で 5 件（`Hash#delete` の block、`dig`、Struct の読み手の再定義ほか） | fuzzer（focus.rb） | tests/rb、広げる前の文法 | tests/rb `interp3_*`、t/hand `garuby_hash_delete_block_dig_1224`・`garuby_struct_reader_redefined_1224` | 4 件は e054df9 |
| `Integer#bit_length`・`Rational(9, 4)`・`Integer#pow` が、演算子を再定義すると終わらない | fuzzer（seed 84・850693・840466） | tests/rb、rubyharness | t/hand `garuby_builtin_with_redefined_int_ops_1224`・`garuby_pow_redefined_ops_1224` | Rational は 4b6790d。`pow` は todo |
| splat つきで呼ぶと、`*rest` の後ろの局所変数が nil で始まらない | fuzzer（seed 820897。`--jit` の差として出た） | tests/rb、rubyharness、jitfuzz の前の回 | tests/rb `rest_nil`、t/hand `garuby_rest_args_locals_nil_1224` | 80a7320 |
| `String#split` に Regexp を渡せない、`throw` が `rescue Exception` に捕まる、`cause` が付かない、`$~` が Fiber ごと | todo の整理（約 640 の式を CRuby と比べた） | fuzzer（生成器が避けている形）。`throw`・`cause` は前から todo にあった | t/hand `garuby_split_regexp_1224`・`garuby_throw_nonlocal_1224`・`garuby_cause_runtime_error_1224`・`garuby_last_match_per_method_1224` | 964ff86（agent sem-1 の merge） |
| 定数・singleton class・Regexp literal の同一性など 6 件 | rubyharness に再現を入れる作業 | 上の全部 | t/hand の `garuby_*_1224` | todo |
| 直しの束（codex interp3）が入れた退行 5 件（program が先に定義した `Rational` の method を上書き、NaN を持つ Struct の `==` ほか） | 手（別の agent の監査）。merge の前 | その束のテスト | tests/rb `interp3_*` | 4763265 |
| クラスで `deprecate_constant` を呼んだ後に初めて使う `Math` が NameError | ruby/spec（core/math、2026-12-24 に初めて流した） | tests/rb、rubyharness、fuzzer | t/hand `garuby_constants_after_deprecate_1224`、tests/rb `lazy_consts_deprecated` | faaaf64 |
| ループの中の `class C; break; end`（`next` も）を受け付けず、file 全体が動かない | CRuby の btest（同） | 同上と todo の整理 | t/hand `garuby_break_in_class_body_1224`・`garuby_class_body_exit_1224`、tests/rb `class_body_exit` | 7032ecb。koruby・saruby も違う |
| `0.instance_eval { def m … }` が Integer 全体のメソッドになる（TypeError） | btest | 同上 | t/hand `garuby_def_in_instance_eval_of_integer_1224`、tests/rb `instance_eval_no_singleton` | 8277927 |
| 同じ Binding での入れ子の `eval` で変数が見えない | btest | 同上 | t/hand `garuby_eval_nested_same_binding_1224`、tests/rb `eval_nested_binding` | b7a1d3f。koruby・saruby も同じ |
| `$stdout = $stderr` の後の `p` が STDOUT に出る、IO に付けた自前の `write` を呼ばない | `.expected` を今の CRuby で流し直す点検（gate-2） | tests/rb（期待値が違っていた）、rubyharness（標準エラーを見ない） | t/hand `garuby_stdout_is_stderr_1224`・`garuby_stdout_own_write_1224`、tests/rb `stdout_redirect` | da3905a |
| 段落モード（`gets("")`・`lines("")`）が空行を余分に返す、limit と `chomp:` の組 | 同上 | 同上 | t/hand `garuby_stringio_paragraph_1224`・`garuby_paragraph_lines_1224`、tests/rb `paragraph_mode` | 1d41b64 |
| 凍結した object への `extend`、`(k..k)` の `<=>` が nil、`[1] + h` の `to_ary` | review（壊す側） | tests/rb、rubyharness、fuzzer | t/hand `garuby_frozen_extend_1224`・`garuby_operand_conversions_1224`、tests/rb `operands_to_ary_frozen_mixin` | e8a1e0d |
| `**nil`・`_` の 2 つある `super`・`\|*a, **k\|`・`rescue "str"`・eval の `yield` / `BEGIN` / flip-flop ほか | ruby/spec の language（失敗を原因ごとに数えた） | tests/rb、rubyharness、fuzzer（生成器が作らない形） | t/hand `garuby_lang_edges_1224`・`garuby_eval_begin_yield_flipflop_1224`、関門の `spec` | 1ce03e3 |
| `Time.method(:now)` が、Time を 1 度使うまで NameError。`Dir` を使うと `"a".encoding` が nil | ruby/spec（読めない file、直した後に悪くなった 9 file） | 上の全部（どれも使った後の形しか見ていない） | t/hand `garuby_lazy_class_methods_1224`、tests/rb `main_public_attr` | 3989139 |
| `class << self` の中の block の `return` が、外のメソッドではなくクラス本体だけを終わらせる。class 本体のジャンプの直し（7032ecb）で、その値を印の Array と取り違えて panic | review（読む・生成した program）。merge の前 | tests/rb（44 の形を試したが、本体に直の `return` と block の `return` の両方がある形が無かった）、ruby/spec、btest | tests/rb・t/hand の `class_body_return_loop_cond` | 次の行と同じ commit |
| ループの条件の中の `break` / `next` が外側のループに効く、`rescue` の class の式の中で `$!` が nil、flip-flop の右側から抜けると状態が残らない | 同上（前からの誤り） | 上の全部 | 同上 | sem-3 の 2 回目の直し |
| sem-2（master 35596cc に入った）: `Random.new(Float::NAN)`・`srand`・`bytes` が FloatDomainError でなく RangeError（`cov_fn82_1129`・`cov_fn157_1130`・`random_number_to_int_1218`） | 行ごとの make test の比較（gate-2 の `mt_cmp.rb`）| PASS の合計の比較（増えた行が減った行を隠す）、cargo test、fuzzer | tests/rb `conversions_and_dead_branches`、rubyharness の該当 file | 460661a |
| sem-2: `[1].flatten(-2**63.0)` が RangeError にならない（`kfail24_1208`） | 行ごとの make test の比較（gate-2 の `mt_cmp.rb`）| PASS の合計の比較（増えた行が減った行を隠す）、cargo test、fuzzer | tests/rb `conversions_and_dead_branches`、rubyharness の該当 file | 460661a |
| sem-2: `(1..3).include?(1..2)` が true（`cov_branch18_1128`） | 行ごとの make test の比較（gate-2 の `mt_cmp.rb`）| PASS の合計の比較（増えた行が減った行を隠す）、cargo test、fuzzer | tests/rb `conversions_and_dead_branches`、rubyharness の該当 file | 460661a |
| sem-2: `Struct#select` が block の中の書き込みを見ない、`filter` の Enumerator の名前（`cov_itmut342_1201`・`w72a_refl_struct_1221`・`kfail30_1208`） | 行ごとの make test の比較（gate-2 の `mt_cmp.rb`）| PASS の合計の比較（増えた行が減った行を隠す）、cargo test、fuzzer | tests/rb `conversions_and_dead_branches`、rubyharness の該当 file | 460661a |
| sem-2: 後からの `include` が、superclass の持つ module をもう 1 度入れる（`mro_chain_stage4_1125`） | 行ごとの make test の比較（gate-2 の `mt_cmp.rb`）| PASS の合計の比較（増えた行が減った行を隠す）、cargo test、fuzzer | tests/rb `conversions_and_dead_branches`、rubyharness の該当 file | 460661a |
| sem-3（merge の前）: `[].zip(nil)`、`intersect?` の Bignum / Hash / NaN、Range の subclass が凍結、`yield if false` が SyntaxError、`$stdout.putc`（9 file） | 行ごとの make test の比較（gate-2 の `mt_cmp.rb`）| PASS の合計の比較（増えた行が減った行を隠す）、cargo test、fuzzer | tests/rb `conversions_and_dead_branches`、rubyharness の該当 file | 460661a と次の commit |
| `rescue` の class が定数のとき、`const_missing`・`===` の中と NameError の `cause` で `$!` が nil、`[**{}]` が `[{}]` | review の 2 回目（前からの誤り） | 上の全部 | tests/rb `class_body_return_loop_cond` | 同上 |
| sem-4: `[2**70] & [2**70]` が `[]`（`[1r] \| [1r]` が 2 個、`-` も）。`Array#&` `\|` `-` が呼び出しの無い `eql` で、Bignum・Rational・Complex・Struct・Hash・Range・自前の `eql?` が等しくない。`[nan].count(nan)` が 0 | sem-3 の review（`intersect?` を直したときの隣の件） | 行ごとの make test、spec・btest、cargo test、fuzzer | tests/rb `array_setops_eql_1224`、t/hand `garuby_array_setops_eql_1224` | 次の commit |
| sem-4: 遅延読み込みの method（late.rb・pack.rb・set.rb・lazy.rb・enumx.rb の stub）を alias して上書きすると無限再帰（`class String; alias zz clone; def clone = zz; end; "a".clone` が SystemStackError / `"a"`）、prepend した `clone` が最初の 1 回だけ 2 度呼ばれる、`private :insert`・`remove_method`（ext.rb の method）が NameError、`Integer.instance_method(:nonzero?).owner` が Integer（Numeric） | 総当たり（`ext.rb` と stub の全 method × alias・private・public・instance_method・undef・remove・prepend）を CRuby と比較 | 行ごとの make test、spec・btest（stub に触る file が無かった）、cargo test | tests/rb `lazy_stub_alias_1224`・`lazy_stub_prepend_1224`、t/hand `garuby_lazy_stub_alias_1224`・`garuby_lazy_stub_prepend_1224` | 次の commit |
| sem-4: `&:foo` が yield のキーワードを位置引数で渡す（ArgumentError）、`Rational#div`・`%`・`divmod` の 0.0 が FloatDomainError（ZeroDivisionError）、`a.map! { a.clear; 9 }` が `[]`（`[9]`） | 照合先 CRuby と todo の再現 | cargo test、行ごとの make test | tests/rb `symproc_kw_rational_div_1224`、t/hand `garuby_symproc_kw_rational_div_1224` | 次の commit |
| sem-4: `Float::INFINITY.step(Float::INFINITY, 1) { }` が無限ループ（何も yield しない）。enumx.rb を const_missing から読むと `__fstep_size` が無く NoMethodError で隠れていた | ruby/spec core/numeric/step_spec.rb の worse（gate の spec 段）。old は NoMethodError で偶然止まっていた | 行ごとの make test（同じ spec の hand に無い） | tests/rb `float_step_infinity_1224`、t/hand `garuby_float_step_infinity_1224` | 次の commit |
| UTF-8 でない String の byte が `+`・`<<`・`concat`・`*`・`[]` で U+FFFD に変わる（`("a" + "\xff").bytes`）、素の String の `dup` が `initialize_copy` を呼ぶ | String の本体を書き直すときに CRuby と比べた（str-1） | tests/rb、rubyharness、fuzzer（不正な byte と hook を作らない） | tests/rb `string_direct`・`string_redefined`、t/hand `garuby_string_invalid_bytes_1224`・`garuby_string_dup_hooks_1224` | 072be7b |
| rails-1d: 起動時の GC stress で segfault（`GARUBY_GC_STRESS=1`）。`std_streams` が新しい STDIN / STDOUT / STDERR の 3 つの Value を Rust の変数に持ったまま次の割り当てをした | io.rs を書いた直後の `GARUBY_GC_STRESS=1` の実行 | cargo test と make test（STRESS 無し）は割り当ての回数が少なく、起動時には collection が起きない | tests/rb `io_file2`（STRESS で流す）、gc_audit の baseline（`base` は roots の index） | 0b9c267 の中（roots に積み、読み直す） |
| rails-1d: `((2**62-3)..).each` が panic（`Value::fixnum(i).unwrap()` が None）。fixnum の上限を越える `Range#each` | gate の mt-plain の panic（cov-19、IO の差で今まで出力が途中で止まり届いていなかった） | t/hand の `cov_*` は届かず、tests/rb に fixnum の上限をまたぐ Range が無かった | t/hand `garuby_range_fixnum_edge_1224` | 本 branch の commit（Range#each） |
| rails-1d: `File.utime(x, y, path)` の x に `Float::INFINITY` や 1e300 で panic（`Duration::from_secs_f64`）。`Time#strftime("%2147483647d")` が数分かけて巨大な String を作る | gate の mt-plain の panic と timeout（cov-183・cov-334 ほか 17 本） | 同上（その行まで届いていなかった） | t/hand `cov_fn183_1130`、`kf1_strftime_chr_disable_1128`（既存） | 本 branch の commit（utime の範囲、strftime の幅の上限 3932160） |
| rails-1d: `IO.pipe` の `read_nonblock` が空の pipe で永久に待つ（`IO::EAGAINWaitReadable` が expected）、`IO.select` が全部 ready と答える | gate の mt-plain の timeout（cov-branch34 ほか） | 同上 | t/hand `garuby_io_nonblock_1224` | 本 branch の commit（poll、docs/unsafe.md IO2） |
| rails-1d: `File.open("f", "w", flags: "x")` が `f` を空にしてから黙って返る（TypeError と `f` が元のまま） | t/hand `k57a_io_open_opts_1220` | tests/rb（IO を試す所が無かった） | t/hand `k57a_io_open_opts_1220` | 本 branch の commit（open の前に引数を検査） |
| `Hash#[]` が利用者の `default` を呼ばない（actual nil / expected `[:d, :x]`。Hash の subclass・特異 method・Hash 自身の上書き） | C 拡張の二つ目の review（`rb_hash_aref`） | 行ごとの make test、spec、btest | tests/rb `hash_default_override_1224`、t/hand `garuby_hash_default_override_1224` | cext-1 |
| `Method#eql?`・`UnboundMethod#eql?`・`hash` が object ごと（actual false / expected true。Hash の key にできない） | 同上（`rb_eql`） | 行ごとの make test、spec | tests/rb `method_eql_hash_1224`、t/hand `garuby_method_eql_hash_1224` | cext-1 |
| `"1_2".to_i` が 1（expected 12） | 同上（`rb_cstr_to_inum`） | 行ごとの make test、spec | tests/rb `to_i_underscore_1224`、t/hand `garuby_to_i_underscore_1224` | cext-1 |
| `define_method(:x, M.instance_method(:x))` の中の `super` が NoMethodError、名前の無い class の NameError の文が `for class ''` | 同上（`rb_call_super`） | 行ごとの make test、spec | tests/rb `define_method_unbound_super_1224`、t/hand `garuby_define_method_unbound_super_1224` | cext-1 |
| `Module.new` を開いた class の名前が `::B`（expected `M1::B`）、`Float.respond_to?(:new)` が true | C 拡張の試験と CRuby の比較 | 行ごとの make test | t/hand `garuby_anon_module_const_names_1224` | cext-1 |
| `\w`・`[\w]` が ASCII 以外の文字にも合う（`"é" =~ /\w/` #=> 0 / nil）、`[[:digit:]]` が全角の数字に合わない | encoding の総当たり（enc-1） | tests/rb、rubyharness、fuzzer（Regexp と非 ASCII の組を作らない） | tests/rb `enc_misc`、t/hand `garuby_regexp_word_ascii_1224` | enc-1 の branch |
| 端のある String の Range が、読む前に全部の要素を作る（`("ab c".."aéあ").first(2)` が 30 秒。1,600 万個で ArgumentError） | encoding の総当たり（enc-1） | cargo test（短い Range だけ） | tests/rb `enc_misc`、t/hand `garuby_string_range_lazy_1224` | enc-1 の branch |
| enc-1（merge の前）: 式展開の例外が `rescue` に届かない（`concat_strings` を「例外を出さない命令」としていたので handler への辺が無い） | CRuby と比べる手書きの試験 | — | tests/rb `enc_misc`、jitfuzz `strings_mix` | enc-1 の branch |
| enc-1（merge の前、review）: `CR_VALID` を非 ASCII と読み、`"é a".split[1] =~ /\xFF/n` が CompatibilityError（expected nil） | 乱数の操作の列（rev-enc） | 総当たり（操作 1 つずつで、切った String を次の操作に渡さない）、`strings_mix`（7 seed に 1 つしか当たらない組） | tests/rb `enc_review`・`enc_review2`、t/hand 同名 `_1224`、`strings_mix` の作り直した String との比較 | baeeff4 |
| enc-1（同）: 壊れた区切りの `lines` の切れ端に「正しい」の印が付き、`upcase` が panic | 両方の review | 総当たり（CRuby 側の誤りとして `lines(壊れた sep)` を外していた） | 同上、検査 build の collector の印の検査 | baeeff4 |
| enc-1（同）: `s << 0x3042` の loop が二次の時間（8 万回 13.96 秒） | 読む review | 全部（1 回ずつの命令数しか測っていない） | tests/rb `enc_loop` | baeeff4 |
| enc-1（同）: 引数の `to_int` が受け手を縮めると `bytesplice`・`setbyte` が panic、`Regexp.new([1], 64)` が panic、`UTF-16` の断片のある `format`・`join` の誤った印、x の group の後の `#` を注釈と読む | 両方の review、検査 build、rubyharness | 総当たり | tests/rb `enc_review`・`enc_review2` | baeeff4 |
| enc-1（同、再 review）: GB18030・EUC-TW の 4 byte の文字が「壊れた文字」の印（bit 31）と重なり、`ord` が例外、`slice!` に誤った印。`match?` と `start_with?(re)` が毎回全体を数える。`cargo test` の heap の試験が表に無い番号を使う | 印の再 review | 総当たり（4 byte の encoding を入れていない）、tests/rb `enc_loop`（正規表現の loop が無い） | tests/rb `enc_review2`・`enc_loop` | enc-1 の branch |
| 同じモジュールを class と superclass の両方に prepend し、その method の lambda（`->{ super() }.call`）か `define_method` の method の中で `super` すると SystemStackError（`[:M, :SC, :M, :C]`）。モジュールの何番目の出現として動いているか（`Vm::super_skip`）を、lambda の frame と `define_method` の frame が持っていなかった | CRuby の test_refinement.rb の独立した例（ref-1） | tests/rb、rubyharness、ruby/spec（モジュールが 2 回ある形の lambda・bmethod が無い） | tests/rb `super_module_twice`、t/hand `garuby_super_module_twice_1224` | ref1 の merge |
| モジュールの method を、そのモジュールを持たない object に `bind` すると `super` が NoMethodError（object の class の method）。`&:name` の block を Proc にすると `lambda?` が false（true） | 同じ（ref-1） | 同じ | 上の 2 本と `refine_symproc` | ref1 の merge |
| ref-1 の途中（master には入っていない）: scope に `"using"` があるだけで遅くなる、BasicObject の中の式展開が落ちる、lambda の `super` が動いている別の出現から辿る、`define_method(:foo, M.instance_method(:foo))` の `super` が無限再帰、`instance_exec { super }` が別の object の method を呼ぶ、`using` した file で同じ IO の method の 2 回目が NoMethodError（遅延の定義が `Vm::serial` を進めない） | 別の agent の review（program を refine で包む道具、super の生成器） | tests/rb 11 本 × 8 通り、CRuby の test_refinement.rb、refine_mix 1,000 seed | tests/rb `super_elsewhere`・`super_bmethod_lambda`・`refine_basic_object`・`refine_io`・`refine_import`・`refine_mixins`・`user_refine_methods`、jitfuzz の `super_mix` | ref1 の merge |
| int-1（merge の前）: 組み込みの loop の 2 周の間に signal の handler が block の `self` に特異クラスを作ると、古い class の機械語を呼び続ける（`--jit`） | review（読む側） | 割り込みの stress 1,884 回、jitfuzz 1,100 seed、mutation 9 種（どれも handler が block の `self` の class を変えない） | tests/rb `int_block_self`、jitfuzz の handler に `$objs` の特異クラスと形 | int-1 の merge |
| int-1（merge の前）: loop の無い再帰 14 通り（`send`・`Method#call`・利用者の `size` / `[]=` / `!` / `to_s` / `to_ary`・`<=>` ほか）が signal で止まらない | review（読む側） | 本物の signal の試験（loop・times・fib・sleep だけ） | tests/run.rs `signals_end_recursions` | 同上 |
| int-1（merge の前）: 2 つ目の signal が 1 命令の間に来ると、機械語の呼び出しの上限が大きいまま残る | review（手順の数え上げ） | 全部（狙って当てられない） | 真の値を VM だけが書く語に分けた。model で 0 通り | 同上 |
| int-1（merge の前）: backquote の間は signal が効かない、signal での終了を `at_exit` の `exit` が消す | review（読む側） | 全部 | tests/run.rs `signals_in_backquotes`・`ends_by_signals` | 同上 |
| int-1（merge の前）: loop と handler の両方で `$n += 1` をすると更新が失われる（200 回中 45〜78）。遅い `opt_*` の入口と、メソッドを呼ぶ前で割り込みを受けていた | review（本物の signal で壊す側） | 割り込みの stress（loop の頭の検査が先に受けるので、ほかの場所では起きなかった） | 受ける場所を CRuby の branch と return に合わせた（docs/interrupts.md 1 の表）。tests/rb `int_updates`、stress は受けうる全部の場所で起きる | 同上 |
| int-1（merge の前）: 起動中（1〜10 ms）の TERM / HUP / USR1 が NoMethodError、signal の処理が利用者の `Hash#key` や `Array#each` を呼ぶ | review（本物の signal で壊す側） | 全部（起動の途中に送る試験が無かった） | prelude の間は待たせ、`trap`・`Process.kill`・例外を Rust で。tests/run.rs `signals_from_outside` に起動中の分 | 同上 |
| int-1（merge の前）: signal が来ている間の `super` が、モジュールの何番目の出現かを見失う（SystemStackError） | review（読む側、2 回目） | 割り込みの stress（signal が来る頻度では、その瞬間に `super` が来なかった）、fuzzer | signal が 1 つも来ない stress（1000000007）で tests/rb 全部を通す段を関門に。`super_occurrence` | 同上 |
| int-1（merge の前）: 例外や `throw` だけで戻る再帰が signal で止まらない | review（読む側、2 回目） | `signals_end_recursions` の最初の 22 形 | 同じ試験に 4 形 | 同上 |
| int-1（merge の前）: `at_exit` の block の 1 つが例外を投げると残りの block が動かず、元の例外の報告も消える。`at_exit` の中の `$!` が nil（前からの誤り） | review の指摘から CRuby と比べて | 全部 | tests/error `int_at_exit_raises` ほか、tests/run.rs `ends_by_signals` | 同上 |
| int-1（merge の前）: `send(:名前)` だけで回る再帰が signal で止まらない（素と `opt_*` 無し） | review（本物の signal で壊す側、2 回目） | `signals_end_recursions` の send の形（`n < 2` の比較が先に受けていた） | 同じ試験に、比較の無い 15 形 | 同上 |
| int-1（merge の前）: handler の中で作った Fiber が signal を待たせず、handler が入れ子に増えて Fiber のスタックが尽きる | review（本物の signal で壊す側、2 回目） | `int_fiber` | tests/rb `int_fiber_in_handler` | 同上 |
| 同じ module を後から superclass や subclass にも mix すると、動いている method・前に作った lambda・止まっている Fiber・Method object の `super` が、別の出現から辿る（`class B < A; include M; end; B.new.r { B.prepend M }` が SystemStackError） | review（ref-1 の 3 回目。番号で直した版は、superclass への include で悪くなっていた） | tests/rb、rubyharness、fuzzer（動いている間に mix する形が無い） | tests/rb `super_late_mix`（988 通り）、t/hand `garuby_super_late_mix_1224`、jitfuzz の `super_mix` | ref1 の merge |
| io-2（merge の前、rails-1d の版）: `f.puts` などの stub が、io.rb を読み込む前に受け手を Rust の変数に取り、GC の後に古い番地へ送る（panic） | review（読む側）の A-1。直し忘れたものを tests/rb 全部の `GARUBY_GC_STRESS=1` で | tests/rb の素と `--jit`、IO の試験だけの GC stress（stub は最初の 1 回しか通らない） | tests/rb `stdio_lazy`・`stdout_redirect`・`stringio` を GC stress で | 319a172 |
| 名前のある local が最後の使用の後に集められ、`WeakRef`・finalizer・IO の自動の close が早すぎる（CRuby は frame の終わりまで生きる）。`x = nil` の後は逆に古い object が register に残る | review（rails-1d の A-3） | 全部（生きている長さを見る試験が無かった） | tests/rb `local_lifetime`、t/hand `garuby_local_lifetime_1225.rb` | io-2 |
| 捨てた Fiber の object が、作っている途中の GC で動いて root に無い | io-2 の試験（GC stress） | tests/rb の Fiber（作った後すぐ使う） | tests/rb `fiber_storage2` | io-2 |
| io-2（merge の前）: 変数の寿命の穴 4 種: 後で付く名前（`lock = new`）、枝で決まり読まれない値、`--jit` で inline した method の local と loop の後の block の写し、別の turn の値を持つ変数（`prev = cur`） | review（読む側）、生成器 `genlife*.rb`（pipe の生死） | tests/rb `local_lifetime`（1 つの形だけ）、GC stress（出力は変わらない） | tests/rb `local_lifetime2`、t/hand `garuby_local_lifetime2_1225.rb`、生成器は trials `2026-12-25-garuby-local-lifetime/gen/` | io-2 |
| io-2（merge の前）: 子に渡す fd の番号が std の「exec の失敗を伝える pipe」に当たり、log に NOEX が書かれ例外が出ない。`system` の子を SIGCHLD の handler が先に取ると成功になる。`exec` の失敗の後 SIGPIPE が既定のまま | review（読む側） | tests/rb `process_spawn`（番号は小さい順だけ） | tests/rb `process_spawn2` | io-2 |
| io-2（merge の前）: 先読みのあるときの `write_nonblock`・`syswrite`・`pwrite` が違う所に書く（`f.gets; f.syswrite("XX")` が file の末尾）、`pread` が書き出し前の分を見ない | review（壊す側） | 操作の列 3,500 本（この 4 つの操作が無かった） | tests/rb `io_review3` | io-2 |
| cwd が消えているとき `File.expand_path("tmp")` が "/tmp"（expected Errno::ENOENT） | review（壊す側） | pathfuzz（cwd はいつもある） | tests/rb `io_review3`、t/hand `garuby_io_review3_1225.rb` | io-2 |
| 変換つきの IO（`r:UTF-16LE:UTF-8`、`"rt"`）: 行の byte を切ってから変換していたので、UTF-16 が読めず `ungetc` が化け、`read(n)` の位置が違う | review（壊す側） | tests/rb の IO の試験（ISO-8859-1 を行で読む形だけ） | tests/rb `io_review3` | io-2 |
| `ruby x.rb \| head -1` で、書く側が Errno::EPIPE の文を出して 1 で終わる（expected: 何も言わず SIGPIPE） | review（壊す側） | 全部（stdout を閉じる試験が無かった） | tests/run.rs `a_closed_stdout_ends_quietly` | io-2 |
| io-2（merge の前、3 回目の review）: 値を作った後、代入の前に別の呼び出しが入ると早く離す（`l = begin; f; ensure; g; end`、`l, m = f, g`） | review | tests/rb `local_lifetime`・`local_lifetime2`、生成器 3 本（代入はいつも値の直後だった） | tests/rb `local_lifetime3`、`GARUBY_CHECK_LOCALS=1` | io-2 |
| io-2（merge の前、同）: `spawn(cmd, err: [:child, 4])` で、子が持たない番号が std の pipe に当たり panic（expected ArgumentError） | review | tests/rb `process_spawn`・`process_spawn2` | tests/rb `local_lifetime3`（最後の節） | io-2 |
| rails-1c（merge の前）: feature は済みで定数の無い autoload の印が外側の class にあると、字句の探索をやめずに外側の定数を返す（`:outer`、expected `:top`） | review（12-24、CRuby の vm_get_ev_const との突き合わせ） | 自作の autoload 58 行、args_mix 1,000 本（済みの feature で印だけ残る形が無い） | tests/rb `autoload_1225` の "stale entry" | rails-1c の merge |
| rails-1c（merge の前）: 引数なしの `super` が、`*rest` が空のとき手前の印つき Hash をキーワードにする。印を付けた method の `inspect` に `**` が出る | review（同じ） | tests/rb、args_mix（`super` の手前に引数のある形が無い） | tests/rb `ruby2_keywords_1225` | 同上 |
| 無名の module の中で作った class の名前が `::C1`（`Module.new` を `const_set` した後も。expected `M::C1`） | Zeitwerk + 当て木つき railsbench（`BaseHelper` を探して NameError） | tests/rb、rubyharness（無名の module の中の `class` の名前を見ない） | tests/rb `class_names_1225`、t/hand `garuby_class_names_1225` | 同上 |
| rails-1c（merge の前）: `Hash#filter_map` を組を 1 つ渡す形に直したとき、2 値を yield する自前の `each` を持つ Hash の subclass が壊れた。`public_instance_method` が利用者の `instance_method` を呼ぶ。`autoload?` が名前の `to_str` を呼ばない。特異クラスの `allocate` の文面 | 関門の mt-plain（行ごとの比較） | tests/rb、review | tests/rb `ruby2_keywords_1225`・`mix_hooks_1225`・`autoload_1225` | rails-1c の merge |
| `Class.instance_method(:new).bind(Proc).call` の値の `inspect` で panic（前からの誤り。Regexp も） | 同じ（program が前より先へ進んで届いた） | 前の版では、その行の前で止まっていた | tests/rb `mix_hooks_1225` の "allocate" | 同上 |
