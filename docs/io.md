# IO・File・Dir・子 process（io-2、2026-12-25）

意味は CRuby と同じ。前の版（rails-1d）の review は
`~/ruby/src/trials/2026-12-22-garuby-jit-teams/handoff/rev-io/REVIEW.md`。

## 1. object

`Kind::Io` の object が `IoData`（`src/io.rs`）を 1 つ持つ。`STDIN`・`STDOUT`・`STDERR`・File・pipe・popen・C 拡張の
socket は**全部同じ形**で、「何番目の標準の stream か」という印は無い。

| field | 中身 |
|---|---|
| `fd` | fd の番号（-1 = 無い）。**番号だけを持ち、Rust の `File` は持たない**: `IO.new(f.fileno)` のように 1 つの fd に 2 つの IO があるのは正しいプログラムで、`OwnedFd` の前提（持ち主は 1 つ）と合わない。C 拡張は `rb_io_descriptor` でこの番号を使う |
| `wfd` | duplex の popen の書く側（-1 = 無い）。CRuby の `tied_io_for_writing` |
| `cbuf`・`order` | 変換した文字（`ext:int` と `"rt"`。CRuby の `cbuf`）。頼まれた分だけ変換するので、後ろは byte のままで `pos` も合う。`order` は UTF-16 / 32 の BOM が言った向き |
| `mode` | bit: 読める・書ける・append・sync・tty・binmode・autoclose・閉じた・初期化した・標準の stream（GC で閉じない） |
| `rbuf` / `rpos` | 先読み。8 KiB ずつ（CRuby と同じ大きさ。子 process と fd を共有するとき、どこまで読んだかが見える） |
| `wbuf` | まだ書いていない byte。8 KiB。`sync` か tty なら使わない |
| `lineno`・`path`・`pid` | popen の子は番号だけ（待つのは `waitpid`） |
| encoding | 外・内の encoding と改行の変換（6 章） |

Value を持たないので、GC は中をたどらない。

- **読みと書きの切り替え**: 書く前に先読みを返し（`lseek`）、読む・seek する前に `wbuf` を書き出す（CRuby の `io_unread` / `flush_before_seek`）。pipe では返せないので、先読みはそのまま残す。
- `read(n)` は先読みが無ければ `n` byte をじかに読む（先読みを増やさない）。`gets` は 8 KiB ずつ。CRuby の `io_bufread` / `rb_io_getline_fast` と同じ形なので、fd の位置も同じになる。

## 2. 待つ: blop

koruby の **blop**（BLocking OPeration。user 2026-12-24）を、saruby が Rust に移した形で持つ（koruby `docs/io_design.md`、saruby `docs/io_design.md`）。語彙は同じ: blop・wait・post・engine・pump。コードは `src/blop.rs`（`unsafe` なし）。

**待つ所は `Vm::blop_wait(op, 期限, top)` だけ、interpreter の thread が眠るのは engine の `pump` だけ。**

| kind | 中身 | result |
|---|---|---|
| `Poll(Vec<PollFd>)` | fd の readiness（1 つ以上） | ready の数。0 = 期限 |
| `Read { fd, buf }` / `Write { fd, buf }` | 1 回の転送。`buf` は**所有権ごと**渡し、結果と一緒に返る | byte 数 / `Err(errno)`（`ETIMEDOUT` を含む） |
| `Timer` | 時間だけ | 0 |
| `Cfunc(Worker)` | 多重化できない C の呼び出しを別の thread で（FIFO の open） | 関数の値 / `ECANCELED` |

- 待っている操作は slab が持ち、待つ側は世代つきの `Id` だけを持つ（C スタックの番地を engine に渡さない）。状態は `Vm` に置く（`thread_local` は遅い: saruby の計測）。
- **engine** は trait（`submit`・`retire`・`pump`）。今あるのは `poll`（`ppoll(2)`）だけ。readiness の engine は `Ready` を報告し、`Read` / `Write` の本体は `Slab::apply_ready` が 1 か所で行う（completion の形に揃える）。io_uring は `Slab::complete` を自分で呼ぶ。epoll・io_uring は作らない。
- **順序**: 必ず「試す → EAGAIN → 待つ → もう一度」。`O_NONBLOCK` の fd はそのまま呼び、blocking の fd（端末・標準の stream・よそから来た fd）は `poll(0)` で聞いてから呼ぶ。書くのは 1 回 4,096 byte まで（POLLOUT が約束する大きさ）。普通の file はそのまま呼ぶ（readiness が無い。遅い disk の間は止まる: readiness の engine の限界、koruby と同じ）。
- **`O_NONBLOCK` にする fd**: `IO.pipe` の両端、popen の親の側、socket。標準の stream はしない（open file description をほかの process と共有する）。子には blocking の fd を渡す。
- **park 規律**: buffer は `IoData` の中（GC の heap の外）。`Read` には空の buffer を渡し、返ってから足す。String の byte への参照を待ちをまたいで持たない。
- **signal**: `Poll` と `Timer` は、handler を走らせて（`check_ints_at`）待ち続ける。`Read` / `Write` は `EINTR` で**返る**: 呼んだ側が buffer を `IoData` に戻し、handler を走らせ、object を取り直して最初から試す。handler が同じ IO を閉じても、同じ IO に書いても、GC が object を動かしてもよい（待っている `Write` が、handler の後に古い buffer を書くことがない）。
- **signal の取りこぼし**は `ppoll` の sigmask で防ぐ: signal を止めてから「来ているか」を見て、`ppoll` が眠るときだけ通す。眠る所が pump 1 か所なので、これで全部に効く（前の案の timer は要らない）。数え上げの確認: `~/ruby/src/trials/2026-12-25-garuby-blop/blop_model.py`。
- **Thread**（docs/threads.md）: `Vm::park` は、済むまでほかの Thread に切り替え、誰も走れないときだけ pump する。`blop_wait` を呼ぶ側は変わらない。
- **1 つの IO を 2 つの Thread が使うとき**: 待つ間、`rbuf` / `wbuf` は操作の側にある。ほかの Thread がその IO を読む・書き出すと、戻った buffer が上書きして失われるので、読む側・書く側に 1 本ずつ順番待ちがある（`IoData::reader` / `writer`、`Vm::io_hold`。CRuby の `write_lock` に当たる）。大きい String の `write` は、途中でほかの Thread の分が混ざらない。同じ Thread の signal の handler は待たずに通る。待っている読みがもう持っている分は、ほかの Thread には見えない（CRuby と同じ）。
- **`close`**: ほかの Thread が読み書きで待っていれば、先にそれを IOError（`stream closed in another thread`）で終わらせ、終わるのを待ってから、残りを書き出して閉じる（`IoData::closer`）。

| Ruby | blop |
|---|---|
| IO の読み書き | `Read` / `Write`、期限は `IO#timeout` |
| `IO.select`・`wait_readable` ほか | `Poll` |
| `sleep` | `Timer` |
| `system`・`` ` ``・popen の `close`・`Process.wait(pid)` | `pidfd_open` の fd の `Poll`、その後 `waitpid(WNOHANG)`。どの子でもよい `wait` と、pidfd が無いときは `Timer`（1 ms から 20 ms まで倍々）で聞き直す（SIGCHLD を trap していれば、それでも起きる） |
| `flock` | `LOCK_NB` で試し、`Timer` で聞き直す。worker に任せないのは、途中でやめたときに取れた lock が残るから |
| FIFO の `open` | `O_NONBLOCK` で試せるのは書く側だけ（ENXIO）。読む側は `Cfunc`。やめるときは worker に signal（`KICK`、64 番）を送って `open(2)` を終わらせる（送っては済んだかを見る、を繰り返す） |
| C 拡張の `rb_wait_for_single_fd`・`rb_io_wait`・`rb_nogvl` | `Poll`・`Cfunc`（cext の側から呼べる入口を置く） |

## 3. 寿命

- **GC で捨てられた IO**: `Drop` が `wbuf` を書き出して fd を閉じる。`autoclose: false` と 0〜2 番は閉じない（CRuby と同じ）。
- **EMFILE / ENFILE**: GC してからもう一度だけ試す（`open`・`pipe`・`dup`・`spawn`）。
- **番号の使い回し**: `close` は番号を -1 にしてから fd を閉じる。1 つの fd に IO が 2 つあるときに 2 つ目の `close` が EBADF になるのは CRuby と同じ。
- **変数が持つ IO は frame の終わりまで生きる**: 7 章。
- `dup` / `clone`: 書き出し、先読みを返してから `dup`（`F_DUPFD_CLOEXEC`）。mode・sync・lineno・encoding・pid を写す。
- `reopen`: 相手を開いてから `dup3` で同じ番号に載せる。失敗しても元の IO は開いたまま。`$stdout.reopen` は fd 1 が変わるので、子 process も `Kernel#puts` もついてくる。
- **終わるとき**: `at_exit` → 例外の報告 → 残っている IO を作った順に書き出す → `STDOUT`。CRuby で見た順と同じ（例外の報告が、溜まっている `STDOUT` より先に出るのも CRuby と同じ）。`exit!` と `exec` は何も書き出さない。子を起こす前には `$stdout` と `$stderr` を書き出す。

## 4. 出力の速い道

`Kernel#puts`・`print`・`p` は `$stdout` の object を見る。`write` を上書きしていない IO なら、その `wbuf` に足すだけ（前は「garuby 自身の STDOUT か」を隠し ivar `@__fd` で見ていた）。`STDERR` へ書く前や `sleep` の前に `STDOUT` を書き出す**ことはしない**（前の版はしていた。CRuby はしない）。

書き込みの失敗は例外になる（`Errno::EPIPE` の文面は `Broken pipe @ io_writev - <STDOUT>`）。終わるときの書き出しの失敗は CRuby と同じく黙る。

## 5. 子 process

`system`・`spawn`・`` ` ``・`popen`・`exec` は、同じ組み立て（`src/process.rb` の `Process.__spec` と `src/process.rs` の `spawn`）を通る。

- `__spec` は引数と option を CRuby の `rb_execarg` と同じ規則で読む: env、shell が要るか、redirect（`:in` / `:out` / `:err` / 番号 / IO / それらの配列 → path・`[path, mode, perm]`・`[:child, n]`・`:close`・IO）、`chdir:`・`umask:`・`pgroup:`・`unsetenv_others:`・`close_others:`。知らない key は ArgumentError。`rlimit_*` は NotImplementedError。
- 起動は `std::process::Command`。3 番以上の fd への redirect と `umask` だけは exec の前の処理（`pre_exec`、`unsafe` 1 か所）で行う。
- 待つのは `waitpid`（2 章の 2 章）。`SIGCHLD` を無視しているとき、待つ間だけ戻すのも 1 か所。
- `$?` は `Process::Status`。`true` を起こして読ませる形はやめた。

## 6. open と encoding

- mode は flags に直して**そのまま `open(2)` に渡す**（`std` の `OpenOptions` は `RDONLY|CREAT` などを拒む）。引数の検査は全部 `open` より前（誤った呼び方で file を空にしない）。
- 未対応の option は黙って無視せず、NotImplementedError にする。
- `r:bom|utf-8`、`rb` の `read` は BINARY、`internal_encoding` があれば変換しながら読む。改行の変換（`"rt"`・`newline:`）は読んだ byte / 書く byte の側でする。

### CRuby と違う所（2026-12-25、97ba7325bc と比べた。review の case 207 本・操作の列 3,500 本・path 28,000 行・glob 16,000 行）

- 待っている `gets` に handler が例外を投げても、それまでに届いた分は buffer に残る（CRuby は落とす）。
- `r+` の FIFO に書いても先読みは残る（CRuby は、`lseek` できないと分かる最初の 1 回だけ捨てる）。
- handler が、いま待っている IO を閉じると `stream closed in another thread` の IOError（CRuby は `deadlock; recursive locking` の ThreadError）。
- `ungetc` はいくらでも戻せる（CRuby は buffer の大きさを超えると IOError）。壊れた文字の `getc` が buffer の境目で 2 byte になることは無い。
- `write` の途中で `to_s` が自分を閉じたとき、IOError になる（CRuby は残りを黙って落とす）。
- `xml: :attr`、`fcntl` に String、`rlimit_*:`、`fork`（`popen("-")`）は NotImplementedError。ほかの変換の option（`invalid:`・`undef:`・`replace:`・`fallback:`・`xml: :text`・改行）は `String#encode` に渡す。
- `Process.detach` が返すのは Thread でない（子を待つのは `value`・`join` のとき）。`pos` は改行を変換しながら読む IO では正しくない（CRuby でも決まっていない）。
- `f.write "X"; f.sync = true; f.close` は書いた分を書き出す。CRuby master は捨てる（1c391ebaeb、#18902 の変更。4.0 は書く）。照合で出る違いはこれ。
- `system` は、子を始めた所で終わりまで待つ。CRuby は SIGCHLD の handler が先に `wait` すると、まれに true（status 0）になる。
- 変換の途中で字が読めないときの `ungetc` の後の `pos`、文面（`chdir` の `dir_chdir0`、Encoding の例外の経路の文）、`IO#fcntl(9999)`（EINVAL でなく NotImplementedError）は違う。
- `ARGF` は object でなく、`$<`・`DATA`・`Pathname`・`ObjectSpace` の finalizer（Tempfile の掃除）・`Process.detach` した子の回収は無いか、足りない（docs/todo.md）。
- `IO.pipe` の fd は最初は blocking（`nonblock?` が false。CRuby は true）。待つときは先に `poll` で聞く。
- `~user` は `/etc/passwd` だけを見る（getpwnam の NSS は通らない）。

## 7. 変数が持つ object の寿命
## 7. 変数が持つ object の寿命

CRuby では名前のある local は frame の終わりまで生きる。`lock = File.open("l"); lock.flock(File::LOCK_EX); ...` で、`lock` を後で使わなくても lock は外れない。
garuby の register 割り当ては最後の使用の後の register を別の値に使っていたので、GC が閉じることがあった。今は代入し直すか frame が終わるまで生きる（docs/design.md 6.6 の 6、費用もそこ）。`lock = nil` で手放せる。後で代入する別名（`lock = new`）、枝で決まる値（`lock = c ? a : b`）、loop で持ち替える値、`--jit` で inline した method の local も同じ。

## 8. File・Dir

- path の関数（`basename`・`dirname`・`join`・`expand_path` ほか）は CRuby の file.c の動きに合わせる（`pathfuzz.rb` で 28,000 行を比べる）。NUL を含む path は ArgumentError。
- `File::Stat` は `stat` を 1 回だけ呼ぶ。`readable?` などは `faccessat(2)` に聞く（補助 group・ACL を自分で数えない）。
- `glob` / `fnmatch` は文字単位。`*` は最後の 1 つだけを覚えて戻る（指数時間にならない）。
- `Dir` は開いた fd を持つ。`read` は必要になってから読む。

## 9. ファイル

`src/io.rs`（object と primitive）、`blop.rs`（待つ）、`io_fd.rs`（`unsafe`: libc の呼び出し。docs/unsafe.md）、`io.rb`（IO と File の method、遅延ロード）、`stdio.rs`（IO の class と最初から要る method）、`process.rs` / `process.rb`（子 process）、`fileext.rb` / `dirext.rb` / `dirglob.rs`。
