# Paper Review Desktop

論文の PDF で気になる一文をなぞって、コメントを書きます。Claude Code や Codex に、引用箇所と前後の本文をまとめて渡せます。共著者には注釈付き PDF を 1 ファイル送れば、いつもの PDF ビューアで指摘を読んでもらえます。

**[ブラウザでデモを試す](https://rozwer.github.io/paper-review-desktop/)**　·　[Windows x64 をダウンロード](https://github.com/rozwer/paper-review-desktop/releases/latest/download/Paper-Review-Windows-x64.zip)　·　[Mac（Apple Silicon）をダウンロード](https://github.com/rozwer/paper-review-desktop/releases/latest/download/Paper-Review-macOS-arm64.zip)

[English](#english) · [简体中文](#简体中文) · [繁體中文](#繁體中文)

[![論文の本文をなぞって指摘を投稿し、「AIに渡す」で依頼文をコピーする様子](docs/walkthrough.gif)](https://rozwer.github.io/paper-review-desktop/)

## サンプル論文で試す

1. [「行間の広さと文章の読みやすさ」](https://rozwer.github.io/paper-review-desktop/)を開き、概要の「短い説明文」をなぞります。スマホでは先に「指摘」を押します。
2. 「何文字くらいの文章ですか？」と書いて「投稿」を押します。スマホでは「一覧」でコメントを確認できます。
3. 「AIに渡す」から依頼文をコピーすると、本文と今書いたコメントが一緒に入ります。普段使っている AI に貼り付けてみてください。

デモの変更は開いているタブに保存されます。「最初に戻す」で元の 3 件に戻せます。[注釈付きのサンプル PDF](https://rozwer.github.io/paper-review-desktop/reviewed.pdf) をアプリで開くと、同じ 3 件に返信できます。

## 自分の論文を開く

上の ZIP を展開し、Windows では `Paper Review.exe`、Mac では `Paper Review.app` を起動します。「開く」で PDF を選んでください。Windows では `pdfium.dll` をアプリと同じフォルダに置きます。[動作環境と初回起動について](#配布とビルド)

Paper Review Desktop は Rust と PDFium で動きます。Python は不要です。

## AIにレビューを渡す

アプリで「AIに渡す」→「依頼文をコピー」を押し、アプリを開いたまま、同じ PC の Claude Code や Codex に貼り付けます。依頼文には本文やコメントを読み出すためのローカル URL が入ります。

たとえば、サンプル PDF の指摘から修正案だけを見たいときは、依頼文の最後にこう書き添えます。

> 指摘 #3 について、表 1 の数値を使って概要の一文を書き直してください。変更前と変更後を並べてください。

元の「参加者は行間の異なる三つの条件で短い説明文を読み、内容に関する設問に答える。」は、たとえば次のように直せます。

> 参加者は、行の高さを 18 pt、21 pt、24 pt に設定した 3 条件で短い説明文を読み、内容に関する設問に答える。

実際に原稿を編集してもらうときは「修正した指摘だけ解決するよう依頼」にチェックを入れてからコピーし、編集するファイルと範囲を伝えます。

> `main.tex` の概要だけを修正してください。文章の難易度をどう揃えたかは著者に確認するので、指摘 #2 は未解決のまま残してください。

別環境の AI に渡すときは「JSONを保存」で書き出し、戻ってきた提案 JSON を「AIの提案を取り込む」に貼り付けて「指摘として追加」を押すと PDF 上に反映されます。

![AIに修正した指摘だけ解決するよう依頼する画面](docs/ai.png)

ターミナルやエージェントからは CLI で直接読み書きすることもできます。

```sh
paper-review read paper.pdf
paper-review propose paper.pdf suggestions.json
paper-review resolve paper.pdf done.json
paper-review export paper.pdf reviewed.pdf
```

`read` はページごとの本文とコメントを JSON で出力します。`propose` で AI の提案を指摘に追加し、`resolve` で対応した指摘を解決できます。`export` はすべてのコメントを注釈付き PDF に保存します。

提案ファイルの例です。`version` は `read` の出力から、引用は対象のページで 1 箇所だけに一致する文章から取ります。

```json
{"version":123,"suggestions":[{"page":1,"quote":"本文からの引用","text":"指摘と修正案"}]}
```

良かった点には提案ごとに `"positive": true` を付けられます。

対応した指摘だけを解決するときは、`read` で最新の `version` とコメントの `id` を確認し、次の形式で `done.json` に保存します。アプリの起動中は `GET /api/ai?doc=原稿名` で同じ情報を読み、`POST /api/comments/resolve?doc=原稿名` にこの JSON を送ることもできます。ヘッダーは `X-Paper-Review: 1` と `Content-Type: application/json` です。

```json
{"version":123,"ids":["1a2b3c4d5e","6f7a8b9c0d"]}
```

保存した JSON には原稿全文とローカルのファイルパスが含まれます。

## 原稿を開いてコメントを書く

初回は端末やブラウザの言語に合わせて表示します。上部の言語メニューで日本語、英語、中国語（簡体字・繁体字）を切り替えられます。AI への依頼文と PDF の注釈ラベルも切り替わり、原稿やコメントの本文はそのまま残ります。

![本文の選択とコメントの一覧](docs/review.png)

アプリを起動し、左上の「開く」から原稿を選びます。PDF の閲覧とコメントは単体で動きます。TeX や PPTX を PDF に変換して開くときは、PC に入っている外部の変換ソフト（TeX 処理系や LibreOffice など）を使います。左上の「元ファイル」から元の TeX や PPTX を結び付けておくこともできます。

PDF 上で指摘を付ける操作は 3 通りあります。

- **本文の選択**では、文字の上からドラッグして複数行を選びます。選んだ文章はコメントに自動で引用されます。
- **範囲の選択**では、余白からドラッグして図表などを囲みます。文字の上から枠を引きたいときは Shift を押しながらドラッグします。
- **ピン**では、一点をクリックしてその場所を指します。

指摘を書いて「投稿」を押すと右の一覧に並びます。投稿したコメントと返信はどちらも「編集」から修正でき、対応が終わった項目は「解決」で整理できます。

## 良かった点を伝える・対応した指摘をまとめて解決する

「この一文で研究の狙いが伝わった」など、残してほしい箇所には投稿欄で「良い点」を付けられます。次の投稿ではチェックが外れます。後から「編集」で切り替えることもできます。「良い点」は未解決の件数に入らず、共有用 PDF には「すべてのコメント」を選んだときに入ります。

「一括解決」を押すと未解決の指摘が並びます。対応したものだけを選んで確定します。たとえば、下の画面では 3 件のうち 2 件を解決し、残りの 1 件は後で見直せます。

![一括解決で対応した2件だけを選んだ画面](docs/batch.png)

## 共有用PDFで往復する

右上の「共有用PDF」から「すべてのコメント」か「未解決のみ」を選び、「PDFを保存」を押すと、注釈付きのコピーを保存できます。

書き出した共有用 PDF は、指導教員や共著者の普段の PDF ビューアで注釈を読めます。Python 版の [paper-review-local](https://github.com/rozwer/paper-review-local) と同じ形式を扱えるため、Python 版で返信や解決を付けて保存し直した共有用 PDF を受け取り、そのままやり取りを続けられます。指摘の文章だけを渡したいときは「未解決をコピー」が使えます。

## Tailscaleで共有する

スマホでは「段幅」で 2 段組の片側を拡大し、「全幅」で元に戻せます。2 本指でも倍率を調整できます。「指摘」を押して文字をなぞると、その部分を引用できます。図表は余白からドラッグして囲みます。タップするとピンを置けます。色の付いた箇所をタップすると、該当するコメントが開きます。「一覧」を閉じても、原稿上の色は残ります。

Tailscale に接続した PC で画面上部の「Tailscale」を押すと、3 つの方法で共有できます。

自分の端末でリンクを開くと、画面上部の「Tailscale」からリンクのコピー、共有時間の変更、共有の終了ができます。共有時間は選んだ時点から数えます。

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


## English

[Try the interactive demo](https://rozwer.github.io/paper-review-desktop/en.html) · [Windows x64](https://github.com/rozwer/paper-review-desktop/releases/latest/download/Paper-Review-Windows-x64.zip) · [Mac (Apple Silicon)](https://github.com/rozwer/paper-review-desktop/releases/latest/download/Paper-Review-macOS-arm64.zip)

[Download a build](https://github.com/rozwer/paper-review-desktop/releases/latest), extract the ZIP and open `Paper Review.exe` on Windows x64 or `Paper Review.app` on Apple Silicon Macs. Choose **English** in the top bar. Drag across text to quote it, Shift-drag to mark a figure, or click to leave a pin. Check **Praise** when you want to highlight a strength. **Resolve multiple** lets you select just the comments you have addressed.

**Share PDF** saves an annotated copy with quotes and replies. **Share with AI** prepares a prompt for a local agent. The JSON includes the full manuscript and local file paths.

## 简体中文

[在线试用](https://rozwer.github.io/paper-review-desktop/zh-Hans.html) · [Windows x64](https://github.com/rozwer/paper-review-desktop/releases/latest/download/Paper-Review-Windows-x64.zip) · [Mac (Apple Silicon)](https://github.com/rozwer/paper-review-desktop/releases/latest/download/Paper-Review-macOS-arm64.zip)

[下载应用](https://github.com/rozwer/paper-review-desktop/releases/latest)，解压后在 Windows x64 上打开 `Paper Review.exe`，在搭载 Apple 芯片的 Mac 上打开 `Paper Review.app`。在顶部选择「简体中文」。拖动选择文字即可引用，按住 Shift 拖动可框选图表，单击可标记位置。想肯定某处的写法时，勾选「亮点」即可。点击「批量解决」，只选择已处理的评论。

「分享 PDF」会生成带有批注、引文和回复的副本。「交给 AI」会为本机的 AI 助手准备提示词。导出的 JSON 包含稿件全文和本地文件路径。

## 繁體中文

[線上試用](https://rozwer.github.io/paper-review-desktop/zh-Hant.html) · [Windows x64](https://github.com/rozwer/paper-review-desktop/releases/latest/download/Paper-Review-Windows-x64.zip) · [Mac (Apple Silicon)](https://github.com/rozwer/paper-review-desktop/releases/latest/download/Paper-Review-macOS-arm64.zip)

[下載應用程式](https://github.com/rozwer/paper-review-desktop/releases/latest)，解壓縮後在 Windows x64 開啟 `Paper Review.exe`，在搭載 Apple 晶片的 Mac 開啟 `Paper Review.app`。在頂端選擇「繁體中文」。拖曳選取文字即可引用，按住 Shift 拖曳可框選圖表，點一下可標記位置。想肯定某處的寫法時，勾選「優點」即可。點選「批次解決」，只選擇已處理的留言。

「分享 PDF」會產生含有註解、引文與回覆的副本。「交給 AI」會為本機的 AI 助理準備提示詞。匯出的 JSON 包含稿件全文與本機檔案路徑。


CLI の出力で使う言語は環境変数 `PAPER_REVIEW_LANG` に `ja`、`en`、`zh-Hans`、`zh-Hant` のいずれかを設定して指定できます。JSON のキーはどの言語でも同じです。
