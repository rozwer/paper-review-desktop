# Paper Review Desktop

たとえば、論文の締切前に組版した PDF を読み返しながら「第 2 節の式 (3) の記号が本文と合っていない」「表 1 の単位が抜けている」と気になった箇所へコメントを付けていくとします。Paper Review Desktop で本文をなぞったり図表を囲んだりして書き残すと、手元の Claude Code や Codex などの AI が、ページごとの本文、コメント、返信、切り抜き画像をそのまま読み出せます。「未解決の指摘をもとに修正案を作って」と頼めば、ページ番号や引用箇所を書き写さずに原稿の修正が進みます。AI が見つけた改善点を JSON で取り込み、PDF 上の指摘として一覧に並べることもできます。

Paper Review Desktop は開発中の Rust 製デスクトップアプリです。Python を入れずに動き、PDF の描画には PDFium を使います。macOS（Apple Silicon）と Windows（x64）を対象にしています。

![原稿の本文や図表に指摘を付け、右側の一覧でコメントと返信を編集している画面](docs/review.png)

## AIにレビューを渡す

画面下の「AIに渡す」を押すと、同じ PC で動く Claude Code や Codex にそのまま貼り付けられる依頼文をコピーできます。別環境の AI に渡すときは「JSONを保存」で書き出し、戻ってきた提案 JSON を「AIの提案を取り込む」に貼り付けて「指摘として追加」を押すと PDF 上に反映されます。

![「AIに渡す」画面で依頼文のコピーや提案JSONの取り込みを行う様子](docs/ai.png)

ターミナルやエージェントからは CLI で直接読み書きすることもできます。

```sh
paper-review read paper.pdf
paper-review propose paper.pdf suggestions.json
```

`paper-review read paper.pdf` で原稿の本文とレビュー内容を読み出し、`paper-review propose paper.pdf suggestions.json` で AI が作った提案 JSON を PDF の指摘として取り込めます。

アプリが外部の AI サービスへ原稿やコメントを自動で送信することはありません。手元の原稿ファイルを自動で書き換えることもありません。

## 原稿を開いてコメントを書く

アプリを起動し、左上の「開く」から原稿を選びます。PDF の閲覧とコメントは単体で動きます。TeX や PPTX を PDF に変換して開くときは、PC に入っている外部の変換ソフト（TeX 処理系や LibreOffice など）を使います。左上の「元ファイル」から元の TeX や PPTX を結び付けておくこともできます。

PDF 上で指摘を付ける操作は 3 通りあります。

- **本文の選択**では、文字の上からドラッグして複数行を選びます。選んだ文章はコメントに自動で引用されます。
- **範囲の選択**では、余白からドラッグして図表などを囲みます。文字の上から枠を引きたいときは Shift を押しながらドラッグします。
- **ピン**では、一点をクリックしてその場所を指します。

指摘を書いて「投稿」を押すと右の一覧に並びます。投稿したコメントと返信はどちらも「編集」から修正でき、対応が終わった項目は「解決」で整理できます。

## 共有用PDFで往復する

右上の「共有用PDF」から「すべてのコメント」か「未解決のみ」を選び、「PDFを保存」を押すと、注釈付き PDF を 1 ファイルで書き出せます。手元の元 PDF は変わりません。

書き出した共有用 PDF は、指導教員や共著者の普段の PDF ビューアで注釈を読めます。Python 版の [paper-review-local](https://github.com/rozwer/paper-review-local) と同じ形式を扱えるため、Python 版で返信や解決を付けて保存し直した共有用 PDF を受け取り、そのままやり取りを続けられます。指摘の文章だけを渡したいときは「未解決をコピー」が使えます。

## Tailscaleで共有する

Tailscale に接続した PC で画面下の「Tailscale」を押すと、3 つの方法で共有できます。

- **自分の端末で開く**を選ぶと、同じ Tailscale アカウントの端末からリンクや QR コードで開いて指摘を閲覧・編集できます。
- **友達と共同レビュー**では、この PC に接続できる相手の Tailscale ログイン名を指定してリンクを渡します。相手は対象原稿とコメントを読み、新しいコメントと返信を追加できます。編集、削除、解決の操作は持ち主だけが行えます。
- **TaildropでPDFを送る**では、自分の端末を選んで注釈付き PDF を送信できます。

共有中は PC とアプリを起動したままにしてください。「共有を終了」で共有を止められます。

## 配布とビルド

[Releases](https://github.com/rozwer/paper-review-desktop/releases) からお使いの OS に合う ZIP を展開します。

- macOS（Apple Silicon）では「Paper Review.app」を開きます。CLI はアプリ内の `Contents/MacOS/paper-review` にあります。
- Windows（x64）では `pdfium.dll` と同じフォルダの `Paper Review.exe` を開きます。WebView2 ランタイムが必要です。CLI は `paper-review.exe` です。

初期版は開発者証明書による署名や Apple の公証を受けていないため、初回起動時に OS が警告を出す場合があります。

ソースからビルドする場合は Rust stable と各 OS のビルドツールを用意してください。macOS はターミナル、Windows は Git Bash で次を実行します。

```sh
bash scripts/pdfium.sh
cargo run --locked -- docs/sample.pdf
bash scripts/package.sh
```

最初のコマンドは [PDFium](https://github.com/bblanchon/pdfium-binaries/releases/tag/chromium%2F8206) を取得して SHA-256 を照合します。最後のコマンドは配布用 ZIP を `dist` に作ります。

画面で開いた原稿のコピーは macOS の `~/Library/Application Support/PaperReview/documents` または Windows の `%LOCALAPPDATA%\PaperReview\documents` に保存します。CLI で PDF のパスを指定したときはそのファイルを直接開きます。レビューは対象の PDF と同じ場所にある `ファイル名.pdf.review` に保存します。アプリで開いているコピーの場所は「AIに渡す」から保存した JSON の `pdf` で確認できます。

TeX は信頼できる原稿だけを開いてください。既定では LuaLaTeX を使います。複数ファイルからなる原稿には、組版済み PDF と主な TeX ファイルを一緒に指定できます。

## ライセンス

[GNU AGPL v3.0 only](LICENSE) で公開しています。レビュー画面右下の「ソース · AGPL」から実行中のアプリのソースコードを取得できます。
