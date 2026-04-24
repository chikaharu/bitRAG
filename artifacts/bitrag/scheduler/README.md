# tren — PWD-local sparse binary-tree job scheduler

`tren` は **常駐デーモンを持たない** ジョブスケジューラです。

- カレント作業ディレクトリ (PWD) の真下に `.tren-<uuid>/` を作る
- そこに **UDP 待ち受けの wrapper プロセス** が貼り付く
- すべてのジョブは **bit_addr** という二進ヒープアドレスで識別する

という構成になっています。
このドキュメントは「動かす側が事故らないための最小限のリファレンス」です。

---

## 1. 環境の用意

```bash
# 一度だけ
cd artifacts/bitrag/scheduler
cargo build --release          # target/release/ に q* と tren-wrapper ができる

# 毎セッション (PATH に target/release/ を通す)
source $TREN/env.sh             # $TREN を未設定でも env.sh が自己解決する
# あるいは:
source artifacts/bitrag/scheduler/env.sh
```

`env.sh` がやること:

1. `$TREN` を `scheduler/` の絶対パスに設定
2. `$TREN/target/release` を `$PATH` に追加 → `qsub` などをフルパスなしで呼べる

それだけです。wrapper は自動終了などはせず、`SIGTERM` / `QUIT` (UDP) を受けるまで居座ります。

`source` 以後はどのディレクトリでも

```bash
cd /path/to/some/workspace
qsub echo hello                 # ここで初回なら .tren-<uuid>/ が自動生成される
```

のように使えます。**wrapper は `qsub` 等の初回呼び出しで自動起動** されるので、明示的に `tren-wrapper` を立てる必要はありません。

---

## 2. bit_addr アドレス体系

ノードは「(疎な) 二分木の二進ヒープ ID」です。
ID を 2 進数の文字列で書いたものが `bit_addr` で、ディレクトリ名にも使われます。

```
                       1                ← root (bit_addr "1", id 1)
                      / \
                    /     \
                  10       11           ← row 1  (id 2, 3)
                 /  \     /  \
               100  101 110  111        ← row 2  (id 4..7)
```

| 関係                          | 計算式                          |
|-------------------------------|--------------------------------|
| root                          | `bit_addr = "1"`,  `id = 1`     |
| 左の子 (parent → child)       | `child_id = parent_id << 1`     |
| 右の子                        | `child_id = parent_id << 1 \| 1`|
| 親                            | `parent_id = id >> 1`           |
| 兄弟                          | `sibling_id = id ^ 1`           |
| depth (root を 0 とする)      | `63 - id.leading_zeros()`       |

要するに **bit_addr の文字列に `0` を足すと左の子、`1` を足すと右の子** になります。

ID の割り当ては BFS 順 (`SUBMIT` の到着順):
n 回目の `qsub` には `id = n` が振られるので、root → row 1 → row 2 …
の順にノードがじわじわ埋まっていきます。

---

## 3. `.tren-<uuid>/` のファイル配置

`qsub` を初めて呼んだディレクトリ (の near-by) に下記レイアウトが作られます。

```
.tren-<uuid>/
├── port                    UDP wrapper の listen ポート (テキスト)
├── pid                     wrapper プロセスの PID    (テキスト)
├── seq                     次に発行する ID (テキスト, atomic に増える)
└── tree/
    └── <bit_addr>/         ノードごとのディレクトリ (例: 1, 10, 11, 100…)
        ├── cmd             ノードが実行するコマンド文字列 (1 行)
        ├── state           WAITING / PENDING / RUNNING / DONE(<n>) / FAILED(<msg>)
        ├── pid             RUNNING 中の子プロセス PID
        ├── log             stdout + stderr をマージしたログ
        ├── exit_code       DONE のときのみ書かれる (FAILED では作られない)
        └── deps            空白区切りの依存 bit_addr 群 (依存なしのときは無し)
```

注意点:

- `find_workdir()` は **cwd から `/` まで** さかのぼって `.tren-*/port` を探します。
  サブディレクトリで `qsub` しても上に既存があればそっちにぶら下がります。
- 同じ階層に複数の `.tren-*` が並んでいる場合は **alive な wrapper を持つ方を優先** します。
  どこにも alive がなければ最初に見つけた stale を返し、`ensure_workdir()` がそれを掃除して
  立て直します。
- `pid` が指す wrapper プロセスが死んでいる workdir は **stale** とみなされ、
  次の `qsub` で削除 → 再作成されます。明示的に掃除したいときは `qworkdir --gc` を使います
  (§4.8 参照)。
- wrapper は **SIGINT / SIGTERM / SIGHUP / UDP `QUIT`** いずれの正常系シャットダウン
  でも自分の `.tren-<uuid>/` を確定的に削除します。シャットダウン中は worker スレッドの
  on-disk への state 書き込みが抑止され、削除はリトライ付きで実行されるため、
  「停止直前に飛んできた state 更新」によって workdir が復活してしまうレースは起きません。
  RAII ガードが `main` の戻り際にもう一度ベストエフォートで再削除します。
  なお `SIGKILL` のような強制終了はハンドラ自体が走らないので削除は走らず、
  この場合は従来どおり後続の sibling auto-GC (本節下記) に拾わせます。
- alive な wrapper はバックグラウンドで **自分の親ディレクトリ内の sibling `.tren-*` を
  定期スキャン** し、`pid` が死んでいるものを `rm -rf` 相当で勝手に消します
  (デフォルト 120 秒間隔)。デバッグなどで自動掃除を止めたいときは
  `TREN_AUTOGC=0` を wrapper の環境変数に渡してください。間隔は
  `TREN_AUTOGC_INTERVAL_SECS=<n>` で上書きできます。
  自動掃除は **同じ親ディレクトリの兄弟だけ** が対象なので、より広い範囲を
  まとめて掃除したいときは引き続き `qworkdir --gc` (§4.8) を使います。
- 自動掃除で消した sibling のうち **直近 16 件** は wrapper が
  `<workdir>/autogc_log` に `<unix_ts_secs> <path>` 形式 1 行ずつ追記し、
  `qstat` の末尾に「Recently auto-cleaned」セクションとして UTC タイムスタンプ付きで
  表示します (§4.5)。stderr ログを掘らなくても掃除が走っていることを確認できます。

---

## 4. コマンド一覧と最小例

すべてのコマンドは `source $TREN/env.sh` 後に PATH 上にあります。
依存ジョブの記法 `--after <addr> ...` と区切り `--` は qsub / qmap で共通です。

### 4.1 `qsub` — 1 ジョブ submit (デフォルトで完了までブロック)

```bash
# 単純ジョブ
qsub echo hello                      # stdout: "1"  (新 root として ID 1)
                                     # stderr: [qsub] node 1 workdir ...
                                     # stderr: [qsub] exit=0
                                     # qsub の終了コード: 0

# 依存ジョブ (1 が終わってから 2 を実行)
A=$(qsub sleep 1)                    # 例: "1"  ←ここで sleep 1 完了まで待つ
B=$(qsub --after $A -- sleep 1)      # 例: "10" ←ここで子の sleep 1 完了まで待つ

# 失敗するジョブ
qsub false                           # stdout: "<addr>"
                                     # stderr: [qsub] exit=1
                                     # qsub の終了コード: 1

# owner タグを付ける (TREN_OWNER 環境変数として子プロセスに渡る)
qsub --owner alice -- ./worker.sh
```

stdout には submit 直後に `bit_addr` だけが出力され、その後 **qsub プロセスは
そのジョブが終わるまでブロック** します。完了すると stderr に
`[qsub] exit=N` が出力され、`N` がそのまま `qsub` のプロセス終了コードに
なります。

| 待ったジョブの最終状態   | `[qsub] exit=N` | `qsub` のプロセス終了コード |
|---------------------------|-----------------|----------------------------|
| `DONE(0)`                 | `exit=0`        | 0                          |
| `DONE(N)` (`N > 0`)       | `exit=1`        | 1                          |
| `FAILED(...)`             | `exit=1`        | 1                          |

つまり `qsub <cmd>` は普通のシェルコマンドと同じく
「投げて → 終わるまで待つ → 終了コードを返す」のセマンティクスを持ちます。
`--after` で連結したチェーンでも、各 `qsub` 呼び出しは
**自分が submit したジョブ** が終わるまでブロックする点に注意してください
(間に挟んだ依存元ジョブの完了は wrapper 側のスケジューリングに任されます)。

スクリプトでは従来どおり `ADDR=$(qsub ...)` で bit_addr を受け取れます。
コマンド置換は qsub の終了を待つので、`$ADDR` を取った時点でそのジョブは
すでに終わっています。

> 「投げっぱなしにして自分は別の作業をする」ような fire-and-forget が必要なら、
> `qsub <cmd> &` のようにシェルでバックグラウンド実行してください。
> 暗黙 wait をオフにする CLI フラグは敢えて用意していません。

### 4.2 `qbind` — gather (複数依存をまとめて 1 ジョブ)

```bash
A=$(qsub make stage1.a)
B=$(qsub make stage1.b)
C=$(qbind $A $B -- make stage2)      # A と B の両方が DONE してから実行
```

### 4.3 `qmap` — scatter (1 テンプレートを複数アイテムに展開)

```bash
# items はファイル / コロン区切り / 単独文字列のいずれか
qmap a:b:c 'echo {}'                 # 3 ジョブ submit, stdout に bit_addr 群
qmap items.txt 'process {} > out/{}.log'
qmap --after 1 -- a:b 'echo after-root {}'
```

`{}` がアイテム文字列に置換されます。

### 4.4 `qwait` — 終了待ち (購読 + フォールバックポーリング)

`qsub` 自体が完了までブロックするので、自分が直前に投げたジョブを待つのに
`qwait` を呼ぶ必要はもうありません。`qwait` は **他のシェルから投げられた
ジョブ** や **複数のアドレスをまとめて待つ** ような用途に使います。

```bash
qwait $A                             # A が DONE/FAILED になるまでブロック
qwait $A $B $C                       # 全部終わるまで待つ (AND)
qwait --any $A $B $C                 # どれか 1 つでも終わったら抜ける (OR)
```

終了コード:

| exit | 意味 |
|------|------|
| `0`  | 全て (または `--any` で どれか 1 つ) が `DONE(0)` |
| `1`  | 1 つでも `DONE(N>0)` または `FAILED` を含む |

UDP `SUB` で wrapper にイベント購読し、500ms 毎にファイル状態でフォールバック確認します。
内部的に使っている待機ループ (`tren::wait_for_addrs`) は `qsub` の暗黙 wait
とまったく同じものです。

### 4.5 `qstat` — ツリー全体の状態表示

```bash
$ qstat
workdir: /tmp/demo/.tren-1a2b3c4d5e6f7080
port:    52731

BIT_ADDR   DPTH STATE          PID          CMD
------------------------------------------------------------------------------
1             0 DONE(0)        12345        sleep 1
10            1 RUNNING        12678        make stage2
11            1 WAITING                     echo deferred

Recently auto-cleaned (last 2):
  2026-04-24T10:11:09Z  /tmp/demo/.tren-deadbeef0000feeb
  2026-04-24T10:09:42Z  /tmp/demo/.tren-cafef00d12345678
```

BFS 順 (= bit_addr を ID にしたときの数値順) で並びます。

末尾の `Recently auto-cleaned` セクションは、wrapper のバックグラウンド
auto-GC (§3) が直近で消した sibling `.tren-*` ディレクトリを新しい順に
最大 16 件表示します。掃除が一度も走っていない wrapper では出ません。
情報源は `<workdir>/autogc_log` (1 行 = `<unix_ts_secs> <path>`) で、
wrapper シャットダウン時には workdir ごと消えるため、再起動後は履歴が
リセットされます。

### 4.6 `qdel` — ジョブを kill

```bash
qdel 10                              # 1 ノード
qdel 10 11 100                       # 複数 OK
```

wrapper に `KILL <addr>` を投げます。RUNNING なら子プロセスを kill し
(`std::process::Child::kill()` ＝ Unix では SIGKILL。フォールバックの pid 経由
パスのみ SIGTERM)、state を `FAILED(killed)` に遷移させます。

### 4.7 `qlog` — マージされた stdout/stderr を表示

```bash
qlog 10                              # tree/10/log をそのまま print
```

### 4.8 `qworkdir` — ディレクトリ位置を吐く / stale 掃除

```bash
qworkdir                             # → /…/.tren-<uuid>
qworkdir 10                          # → /…/.tren-<uuid>/tree/10
qworkdir --gc                        # cwd 配下の stale な .tren-<uuid>/ を一括削除
qworkdir --gc -n                     # dry-run (削除候補だけを表示)
```

`cd "$(qworkdir 10)"` して `cat state cmd log` する用途を想定しています。

`--gc` は cwd を再帰的に下って `.tren-*` を探し、`pid` が指す wrapper プロセスが
すでに死んでいるものだけを `rm -rf` 相当で消します。alive な workdir はそのまま残ります
(出力に `alive : <path>` として列挙されます)。`.git` などの隠しディレクトリ配下には潜らないので、
リポジトリ内で雑に走らせても安全です。

---

## 5. オプション系コマンド

タスクの主目的 (qsub/qstat/qwait のドキュメント化) からは外れますが、
バイナリは PATH に居るので参考までに:

- `qrun` — `qsub` + `qwait` + マーカーファイル書き込みを 1 コマンドで。
  `qrun --parallel cmd1 ::: cmd2 ::: cmd3` で複数 submit + AND 待ち。
- `qwait-mark` — `qwait` 結果を `processed` ファイルに `1` / `-1` で追記。
- `qclone --depth N` — `:` (no-op) ジョブで深さ `N` の二分木を **形だけ**
  事前確保し、葉の bit_addr 一覧を stdout に並べる。
  旧 daemon-era で「サブスケジューラを fork する」用途だったコマンドの後方互換ポート。
- `qowner {create,list,drop,kill}` — 旧 owner registry の名残り。
  新 arch では owner はただの `TREN_OWNER` env tag なので、ほぼ no-op。

---

## 6. ありがちな落とし穴

1. **「PWD ローカル」だと忘れる**:
   別ディレクトリで `qsub` するとそっちで wrapper が新しく立ちます。
   既存ツリーを操作したいなら `cd "$(qworkdir)/.." `(workdir の親) で動かしてください。
2. **`qwait` が即 exit 1**: 既に `FAILED` または `DONE(N>0)` のノードを待つと
   初回ポーリングで条件成立 → exit 1 します。状態は `qstat` で先に確認を。
   `qsub` の暗黙 wait も同じロジックなので、依存元 (`--after` で指定したアドレス)
   がすでに失敗していると、submit したジョブが `WAITING` のまま動かず、
   `qsub` がそこで張り付くケースがあります。チェーン途中で何か壊れたときは
   `qstat` でツリー全体を確認してください。
3. **`bit_addr` は 2 進文字列**: `qdel 2` ではなく `qdel 10` です (id 2 = bit_addr "10")。
4. **wrapper は自然死しない**: `SIGTERM` か UDP `QUIT` を送らない限り wrapper は
   居座ります。同じディレクトリで使い終わったら `kill "$(cat .tren-*/pid)"` か、
   ディレクトリごと消す前に `udp_request` で `QUIT` を送ってください。
5. **強制終了後に残る stale な `.tren-*`**: `SIGKILL` などハンドラが走らない形で
   wrapper を落とした場合のみ workdir がディスクに残ります。`SIGINT` / `SIGTERM` /
   `SIGHUP` / UDP `QUIT` で正しく落とせば wrapper は自分で削除します (§3 参照)。
   `find_workdir()` は同じ階層に alive な workdir があればそちらを優先するので
   「stale が新しい submit を吸い込む」事故は起きませんが、ディスクは食ったままです。
   alive な wrapper は **自分の親ディレクトリ内の sibling だけ** はバックグラウンドで
   自動的に掃除するので、同じ場所で `qsub` を回し続けている限り stale はじわじわ
   消えていきます (§3 参照, opt-out は `TREN_AUTOGC=0`)。
   別ディレクトリに散らばった stale もまとめて掃除したいときは `qworkdir --gc` (§4.8) を
   回すと cwd 配下を再帰的に処理できます。

---

## 7. プロトコル概要 (拡張する人向け)

wrapper は localhost UDP に対し以下の line-oriented リクエストを受け付けます。
詳細は `src/bin/tren_wrapper.rs` 冒頭のコメントを参照。

```
SUBMIT\n<deps>\n<cmd>\n        → "OK <bit_addr>" または "ERR ..."
KILL <bit_addr>                → "OK killed"     または "ERR ..."
SUB <bit_addr_or_*> <port>     → "OK subscribed"  (state 変化を UDP push)
UNSUB <port>                   → "OK unsubscribed"
QUIT                           → "OK" 後に shutdown
```

state push は購読側に `STATE <bit_addr> <state_label>\n` で届きます。
ライブラリ側 API (`tren::*`) は `src/lib.rs` を参照。
