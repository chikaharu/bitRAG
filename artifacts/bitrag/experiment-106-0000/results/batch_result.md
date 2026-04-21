# jarus バッチ結果

| # | 日本語クエリ | rustc | iters | kept(u/t/f) | LLM キーワード |
|---|-------------|-------|-------|-------------|----------------|
| 1 | HashMapを使って文字列の出現回数を数える | ✓ | 1 | 6/3/3 | `HashMap std collections hash_map fn count struct HashMap enum Option std result Result` |
| 2 | Displayトレイトを実装した構造体を定義する | ✓ | 13 | 0/0/0 | `struct Display trait std lib path fn struct enum` |
| 3 | イテレータでベクタをフィルタして合計を求める | ✓ | 13 | 0/0/0 | `Iterator Vector Filter Sum Rust std iter filter fold reduce Result Option Vec Box String` |
| 4 | エラー型としてenumを使いResult型で返す | ✓ | 13 | 0/0/0 | `enum Result std error std result` |
| 5 | ライフタイムを持つ構造体とメソッドを定義する | ✓ | 13 | 0/0/0 | `struct lifetime std lifetime` |
| 6 | スレッドを生成してチャネルでメッセージを送る | ✓ | 13 | 0/0/0 | `std thread spawn std channel send std sync Mutex RwLock std collections Vec std collections HashMap std collections BTreeMap std collections HashSet std collections BTreeSet std collections BinaryHeap std collections LinkedList std collections VecDeque std collections HashMap std collections BTreeMap std collections HashSet std collections BTreeSet std collections BinaryHeap std collections LinkedList std collections VecDeque std thread join std thread sleep std thread park std thread unpark std thread yield std thread join std thread sleep std thread park std thread unpark std thread yield std sync Arc std sync Mutex RwLock std sync RwLockReadGuard std sync RwLockWriteGuard` |

**rustc 通過率: 6 / 6**
