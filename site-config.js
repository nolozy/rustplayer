/**
 * RustPlayer Homepage Configuration
 *
 * 【今後サイトを一般公開する手順 / How to go public later】
 * 1. 下の `passwordGateEnabled` を `false` に変更
 * 2. `publicDownloadUrl` に配布ZIPのURLを設定
 * 3. index.html の `<meta name="robots" content="noindex, nofollow" />` を削除
 */
window.SITE_CONFIG = {
  // true = テスト配布用パスワード保護 ON / false = 一般公開モード
  passwordGateEnabled: true,

  // Release metadata
  version: "v0.4.1",
  zipFilename: "RustPlayer-v0.4.1-win-x64.zip",
  zipSizeLabel: "47.9 MB",
  zipSha256: "9cd4b5cac5c328af98a7a344b4af67353955fdac30f276ab7b85ce22d1658c58",

  // 一般公開モード (passwordGateEnabled: false) のときに使われるダウンロードURL
  publicDownloadUrl: "",

  // パスワード保護用パラメータ（平文パスワードや直リンクは含まれません）
  gateSaltHex: "bf33e74e19d14f375532b4c439129572",
  gateHashHex: "5bd4b78a231f6f4fb712fd5c5569b09fae8ee8474fdc1ee7ed7b54ed4d565ab8",
  encryptedDownloadUrlB64:
    "byIe69kU9rkpZOlSWFju1r8mhK89B20FJ67Y+FFBiKNDY5hS89CGgBAQM7gvjmOgfvJJnwjDgotyTsUE9drmoGAbIHWk/Ok2mPNgUGQI+sbpYAa1OO+4OeIaCw==",
};
