# RustPlayer

[English](README.en.md) · [公式サイト](https://rustplayer.nolozy.com/) · [ダウンロード](https://github.com/nolozy/rustplayer/releases/latest) · [フィードバック](https://rustplayer.nolozy.com/feedback)

長い録画を見ながらメモを取る人のための、軽い Windows 用動画プレーヤーです。Rust・egui・libmpv で作られ、Electron は使っていません。

![RustPlayer の画面](docs/screenshot-ja.png)

## できること

- **長い録画を軽く再生**：9時間・14 GB の MP4 でも、必要な部分だけを読みながら再生します
- **ウィンドウ表示では動画に UI を重ねない**：操作は下のバーと右の欄にまとまっています（全画面では、下端にマウスを寄せたときだけバーが出ます）
- **時刻つきのメモ**：`Ctrl+T` で今の時刻を書き込み、書いた時刻はシークバーの印になります
- **フレームの保存とコピー**：`Ctrl+S` で PNG 保存、`Ctrl+Shift+S` でクリップボードへ
- **コマ送り・A-Bループ・0.25〜3倍速**
- **字幕と複数の音声トラック**の切り替え、透過動画の市松模様表示
- **日本語と英語**に対応。利用状況の送信はしません

## 使い方

1. [最新版](https://github.com/nolozy/rustplayer/releases/latest)の ZIP をダウンロードして、好きなフォルダーに展開します
2. `RustPlayer.exe` を開き、動画をドロップします

`RustPlayer.exe`・`libmpv-2.dll`・`vulkan` フォルダーは同じ場所に置いてください（ZIP の中から直接開くと再生できません）。対応環境は Windows 10 / 11（x64）です。

exe に電子署名がないため、初回に「Windows によって PC が保護されました」と表示されることがあります。その場合は「詳細情報」→「実行」で開けます。ファイルが正しいかは、Release に載せた SHA-256 で確かめられます。

## 主なキー操作

アプリ内では `F1` で一覧を開けます。

| キー | 動作 |
| --- | --- |
| `Space` / `K` | 再生・一時停止（入力中は `Ctrl+Space`） |
| `←` / `→`、`J` / `L` | スキップ、10秒移動 |
| `,` / `.` | 1フレーム戻る・進む |
| `↑` / `↓`、`M` | 音量、ミュート |
| `[` / `]`、`1` | 再生速度、等速に戻す |
| `A` / `B` / `R` | A-Bループの始点・終点・解除 |
| `Alt+←` / `Alt+→` | 前・次の動画 |
| `Tab` | メモ欄を開く・閉じる |
| `Ctrl+T` | 今の時刻をメモに書く |
| `N` / `Shift+N` | 次・前の印へ移動 |
| `F11` / ダブルクリック | フルスクリーン（`Esc` で戻る） |
| `Ctrl+I` | 動画の情報 |

## 通信について

外部と通信するのは、更新の確認（GitHub）と、自分で更新を実行したときのダウンロードだけです。起動時の確認は、右下の `•••` メニューから止められます。

## ソースからビルドする

必要なもの：

- [Rust](https://rustup.rs/) の `stable-x86_64-pc-windows-gnullvm`
- LLVM-MinGW（`winget install MartinStorsjo.LLVM-MinGW.UCRT`）

```powershell
rustup toolchain install stable-x86_64-pc-windows-gnullvm
rustup override set stable-x86_64-pc-windows-gnullvm
.\setup_mpv.ps1   # libmpv-2.dll と Vulkan の部品を取得（初回のみ）
.\build.ps1       # RustPlayer.exe を作る
```

テストは `cargo test` です。数時間の MP4 で確かめる項目は、環境変数 `RUSTPLAYER_TEST_LONG_MP4` に動画のパスを入れると実行されます。

`cargo build --features uitest` でビルドすると、`RUSTPLAYER_UITEST`（操作を書いた台本）と `RUSTPLAYER_UITEST_OUT`（出力先）で画面操作を自動で試せます。配布版には含まれません。

## フィードバック

開発は一人で行っています。GitHub の Issue とプルリクエストは受け付けていません。不具合の報告やご要望は、[フィードバックページ](https://rustplayer.nolozy.com/feedback)へお願いします。

## ライセンス

[GNU General Public License v3.0](LICENSE)

同梱している libmpv などのライセンスは [THIRD-PARTY-LICENSES.txt](THIRD-PARTY-LICENSES.txt) にまとめています。
