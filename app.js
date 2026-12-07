(() => {
  const CFG = window.SITE_CONFIG || {};
  const SESSION_KEY = "rustplayer_preview_unlocked_url_v1";

  // -------------------------------------------------------------------------
  // 1. Bilingual Dictionary (Japanese default / English toggle)
  // -------------------------------------------------------------------------
  const I18N = {
    ja: {
      "gate.title": "テスター限定プレビュー",
      "gate.desc":
        "共有されたパスワードを入力すると、ホームページの閲覧と Windows 版テストビルドのダウンロードが可能になります。",
      "gate.submit": "ロックを解除して開く",
      "gate.wrong": "パスワードが正しくありません。もう一度ご確認ください。",
      "gate.checking": "確認中...",
      "hero.cardSub": "9時間24分の長尺MP4再生時（標準プレーヤー比 約半分）",
      "hero.headline":
        '長尺動画も重くならない、<br /><span class="hl">Rust製</span>ネイティブ動画プレーヤー。',
      "hero.lead":
        "Electron ゼロ。9時間超・14GB の MP4 でも独自ストリーミング読込でメモリ消費を約半分に抑制。動画の上に UI を重ねないクリーンな設計と、時刻付きプロンプトメモ欄を搭載。",
      "hero.downloadBtn": "Windows版をダウンロード",
      "hero.benchBtn": "実測ベンチマークを見る",
      "hero.meta":
        "無料 · ポータブルZIP (47.9 MB) · Windows 10 / 11 (x64) · インストール不要",
      "nav.readme": "概要",
      "nav.perf": "パフォーマンス",
      "nav.features": "特徴",
      "nav.prompt": "プロンプト連携",
      "nav.install": "導入手順",
      "nav.shortcuts": "ショートカット",
      "readme.title": "ダウンロードして展開、そのまま再生。",
      "tabs.portable": "Portable ZIP",
      "tabs.specs": "動作環境・仕様",
      "tabs.formats": "対応形式",
      "readme.zipDesc":
        "RustPlayer.exe (4.3 MB) + libmpv-2.dll + README.txt 同梱 · レジストリ変更なし",
      "readme.dlCta": "ZIP をダウンロード (47.9 MB)",
      "common.copy": "コピー",
      "common.copied": "コピーしました",
      "specs.privacy": "完全オフライン・通信ゼロ",
      "perf.title": "9時間・14.3GB の動画で測った実測値。",
      "perf.sub":
        "長尺 MP4 の巨大な moov インデックス（54 MB）をメモリに全展開せず、約 0.2 MB のチェックポイントから遅延読込。Windows 標準プレーヤーの約半分のメモリで再生します。",
      "perf.m1": "14.3GB / 9.4h 再生時\n(Private Working Set)",
      "perf.m2": "通常 1080p 動画再生時\n(CPU 約 0.2〜1.3%)",
      "perf.m3": "起動直後・待機時\n(アイドル CPU 0.0%)",
      "perf.m4": "9.4時間 MP4 の\n独自遅延インデックス",
      "perf.raceCap":
        "<strong>タスクマネージャー メモリ比較</strong> — 14.3 GB / 9時間24分 (1080p60 H.264) 再生中",
      "perf.replay": "アニメーション再再生",
      "perf.wmp": "Windows メディア プレーヤー",
      "perf.pv": "Windows フォト ビューアー",
      "perf.videoCap": "タスクマネージャー実測比較（10秒・無音ループ）",
      "feat.title": "動画を見返す人のための、無駄のない機能。",
      "feat.f1t": "長尺 MP4 遅延ストリーミング",
      "feat.f1d":
        "2 MB 以上の大きな moov を持つ配信アーカイブや長時間録画を自動で遅延解析。5時間地点へのシークも一瞬で完了し、RAM を圧迫しません。",
      "feat.f2t": "動画の上に UI を一切重ねない",
      "feat.f2d":
        "再生画面の端まで1ピクセルも隠さないクリーンなフラットダーク UI。シークバーやボタンはすべて下ドックに分離しています。",
      "feat.f3t": "1時間超え H:MM:SS & コマ送り",
      "feat.f3d":
        "長尺動画のシークバーも崩れない動的レイアウト。±5秒スキップ、±1秒（Shift）、前後1フレーム送り、0.25x〜3.0x 倍速、A-Bループ対応。",
      "feat.f4t": "日本語 IME 完全対応プロンプト欄",
      "feat.f4d":
        "必要なときだけ右から開けるメモ欄を搭載。Windows の日本語変換候補がカーソル直下に表示され、変換確定の Enter で誤改行しません。",
      "feat.f5t": "同フォルダ内の連続再生・切替",
      "feat.f5d":
        "ボタンまたは Alt+← / Alt+→ で同じフォルダ内の前後動画へ即移動。動画ごとのプロンプトメモも自動で保存されます。",
      "feat.f6t": "ハードウェアデコード & 完全ローカル",
      "feat.f6d":
        "libmpv + D3D11VA による GPU デコードで CPU 負荷を抑制。外部通信・テレメトリは一切ありません。",
      "prompt.title": "再生しながら時刻付きメモを書いて、そのままコピー。",
      "prompt.sub":
        "普段は閉じてスッキリ再生。分析や編集指示を出したいときだけ Tab / Ctrl+P で右サイドバーを開き、Ctrl+T で現在時刻を差し込めます。下のデモでお試しください。",
      "prompt.demoHint": "右の「時刻を挿入」ボタンを押すと現在時刻が追記されます",
      "prompt.demoFmt": "形式: 00:12.34 / 00:12 / 00:00:12.34 / 秒",
      "prompt.mockTitle": "プロンプト・メモ",
      "prompt.insert": "時刻を挿入",
      "inst.title": "3ステップですぐに試せます。",
      "inst.s1t": "ZIP をダウンロード＆展開",
      "inst.s1d":
        "RustPlayer-v0.4.0-win-x64.zip を任意のフォルダにすべて展開してください。RustPlayer.exe と libmpv-2.dll は必ず同じフォルダに置きます。",
      "inst.s2t": "SmartScreen の警告を通過",
      "inst.s2d":
        "初回起動時に「Windows によって PC が保護されました」と出た場合、未署名ビルドのため「詳細情報」→「実行」をクリックしてください。",
      "inst.s3t": "動画をドロップして再生",
      "inst.s3d":
        "MP4 などの動画ファイルをウィンドウへドラッグ＆ドロップするか、Ctrl+O から開いてすぐ再生できます。",
      "sc.title": "キーボードショートカット",
      "sc.play": "再生 / 一時停止",
      "sc.playEdit": "入力中でも再生 / 一時停止",
      "sc.skip5": "5秒戻る / 進む（Shift で ±1秒）",
      "sc.skip10": "10秒戻る / 進む",
      "sc.frame": "1フレーム戻る / 進む",
      "sc.speed": "速度調整（0.25x–3.0x / 1.0x）",
      "sc.sibling": "同フォルダの前 / 次の動画",
      "sc.sidebar": "右プロンプト欄を開閉",
      "sc.insert": "現在時刻をプロンプト欄へ挿入",
      "sc.copyTs": "現在時刻をコピー",
      "sc.ab": "A-Bループ設定 / 解除",
      "sc.openMute": "ファイルを開く / ミュート",
      "footer.top": "トップへ戻る",
      "footer.dl": "ダウンロード",
    },
    en: {
      "gate.title": "Private Tester Preview",
      "gate.desc":
        "Enter the shared access password to view the homepage and download the Windows preview build.",
      "gate.submit": "Unlock & Enter",
      "gate.wrong": "Incorrect password. Please check and try again.",
      "gate.checking": "Verifying...",
      "hero.cardSub": "Playing a 9h 24m 14.3GB MP4 (~half the RAM of Media Player)",
      "hero.headline":
        'A video player for Windows that <span class="hl">never lags</span> on 14GB files.',
      "hero.lead":
        "Zero Electron. Streams multi-hour MP4 recordings with a 0.2 MB lazy index, cutting memory nearly in half compared to Windows Media Player. Zero UI over your video, plus a toggleable timestamp prompt sidebar.",
      "hero.downloadBtn": "Download for Windows",
      "hero.benchBtn": "See Benchmarks",
      "hero.meta":
        "Free · Portable ZIP (47.9 MB) · Windows 10 / 11 (x64) · No installer required",
      "nav.readme": "README",
      "nav.perf": "Performance",
      "nav.features": "Features",
      "nav.prompt": "Prompt Sidebar",
      "nav.install": "Install",
      "nav.shortcuts": "Shortcuts",
      "readme.title": "Download, extract, and press play.",
      "tabs.portable": "Portable ZIP",
      "tabs.specs": "System & Specs",
      "tabs.formats": "Formats",
      "readme.zipDesc":
        "Includes RustPlayer.exe (4.3 MB) + libmpv-2.dll + README.txt · Zero registry edits",
      "readme.dlCta": "Download ZIP (47.9 MB)",
      "common.copy": "Copy",
      "common.copied": "Copied",
      "specs.privacy": "100% offline · Zero telemetry",
      "perf.title": "Measured on a real 14.3 GB, 9.4-hour MP4.",
      "perf.sub":
        "Instead of expanding a 54 MB moov table into 140+ MB of RAM, RustPlayer builds a 0.2 MB checkpoint index and streams frames on demand—using roughly half the memory of built-in Windows players.",
      "perf.m1": "14.3GB / 9.4h Playback\n(Private Working Set)",
      "perf.m2": "Standard 1080p Playback\n(~0.2–1.3% CPU)",
      "perf.m3": "Idle / No Video Loaded\n(0.0% Idle CPU)",
      "perf.m4": "Lazy Checkpoint Index\nfor 9.4h MP4",
      "perf.raceCap":
        "<strong>Task Manager Memory Comparison</strong> — 14.3 GB / 9h 24m (1080p60 H.264)",
      "perf.replay": "Replay animation",
      "perf.wmp": "Windows Media Player",
      "perf.pv": "Windows Photos Viewer",
      "perf.videoCap": "Live Task Manager Comparison (10s muted loop)",
      "feat.title": "Built for reviewing footage, with zero clutter.",
      "feat.f1t": "Lazy MP4 Streaming Demuxer",
      "feat.f1d":
        "Automatically engages for MP4s with large moov atoms (>= 2 MB). Seek to hour 5 instantaneously without loading 140 MB of seek tables into RAM.",
      "feat.f2t": "Zero UI Overlaid on Video",
      "feat.f2d":
        "Not a single pixel of your footage is covered by floating bars or blurs. All controls live cleanly in the flat dark bottom dock.",
      "feat.f3t": "Multi-Hour H:MM:SS & Frame Step",
      "feat.f3d":
        "Dynamic seekbar timestamps for 1+ hour recordings, ±5s / ±1s skips, single-frame step (, / .), 0.25x–3.0x speed, and A-B loop.",
      "feat.f4t": "IME-Safe Prompt & Timestamp Sidebar",
      "feat.f4d":
        "Keep it hidden until needed (Tab / Ctrl+P). Proper Windows Japanese IME candidate positioning and Enter-confirm handling without accidental newlines.",
      "feat.f5t": "Instant Folder Prev / Next",
      "feat.f5d":
        "Jump across sibling videos in the same directory with buttons or Alt+Left / Alt+Right. Notes persist automatically per video file.",
      "feat.f6t": "Hardware Decode & Strictly Local",
      "feat.f6d":
        "GPU-accelerated D3D11VA decoding via libmpv keeps CPU cool. Completely portable, zero network requests, zero telemetry.",
      "prompt.title": "Write timestamped review notes as you watch.",
      "prompt.sub":
        "Stay focused on the video with the sidebar closed. Press Tab or Ctrl+P to open your prompt pad, hit Ctrl+T to drop the current timestamp, and copy everything in one click.",
      "prompt.demoHint": 'Click "Insert Timestamp" on the right to try it live',
      "prompt.demoFmt": "Formats: 00:12.34 / 00:12 / 00:00:12.34 / sec",
      "prompt.mockTitle": "Prompt & Notes",
      "prompt.insert": "Insert Timestamp",
      "inst.title": "Up and running in 3 steps.",
      "inst.s1t": "Download & Extract ZIP",
      "inst.s1d":
        "Extract RustPlayer-v0.4.0-win-x64.zip anywhere. Keep RustPlayer.exe and libmpv-2.dll in the same folder.",
      "inst.s2t": "Get Past SmartScreen",
      "inst.s2d":
        'Because this preview build is unsigned, Windows may show "Windows protected your PC". Click "More info" → "Run anyway".',
      "inst.s3t": "Drop a Video & Play",
      "inst.s3d":
        "Drag and drop any MP4/MOV/MKV/WebM file onto the window, or press Ctrl+O to browse.",
      "sc.title": "Keyboard Shortcuts",
      "sc.play": "Play / Pause",
      "sc.playEdit": "Play / Pause while typing",
      "sc.skip5": "Skip ±5s (hold Shift for ±1s)",
      "sc.skip10": "Skip ±10s",
      "sc.frame": "Previous / Next frame",
      "sc.speed": "Playback speed (0.25x–3.0x / 1.0x)",
      "sc.sibling": "Prev / Next video in folder",
      "sc.sidebar": "Toggle prompt sidebar",
      "sc.insert": "Insert current timestamp",
      "sc.copyTs": "Copy current timestamp",
      "sc.ab": "Set / Clear A-B loop",
      "sc.openMute": "Open file / Mute",
      "footer.top": "Back to top",
      "footer.dl": "Download",
    },
  };

  let currentLang = localStorage.getItem("rustplayer_lang") || "ja";
  if (currentLang !== "ja" && currentLang !== "en") currentLang = "ja";

  function applyLang(lang) {
    currentLang = lang;
    localStorage.setItem("rustplayer_lang", lang);
    document.documentElement.lang = lang;
    const dict = I18N[lang];
    document.querySelectorAll("[data-i18n]").forEach((el) => {
      const key = el.getAttribute("data-i18n");
      if (dict[key] !== undefined) {
        if (dict[key].includes("\n")) {
          el.innerHTML = dict[key].replace(/\n/g, "<br />");
        } else {
          el.textContent = dict[key];
        }
      }
    });
    document.querySelectorAll("[data-i18n-html]").forEach((el) => {
      const key = el.getAttribute("data-i18n-html");
      if (dict[key] !== undefined) el.innerHTML = dict[key];
    });
    document.querySelectorAll(".js-lang-toggle").forEach((btn) => {
      btn.textContent = lang === "ja" ? "EN" : "日本語";
    });
  }

  document.querySelectorAll(".js-lang-toggle").forEach((btn) => {
    btn.addEventListener("click", () => applyLang(currentLang === "ja" ? "en" : "ja"));
  });

  // -------------------------------------------------------------------------
  // 2. Theme Toggle (Dark default, Light optional)
  // -------------------------------------------------------------------------
  const themeBtn = document.getElementById("theme-toggle");
  const themeIcon = document.getElementById("theme-icon");
  let theme = localStorage.getItem("rustplayer_theme") || "dark";

  function applyTheme(t) {
    theme = t;
    localStorage.setItem("rustplayer_theme", t);
    if (t === "light") {
      document.documentElement.setAttribute("data-theme", "light");
      if (themeIcon) themeIcon.textContent = "☾";
    } else {
      document.documentElement.removeAttribute("data-theme");
      if (themeIcon) themeIcon.textContent = "☀";
    }
  }
  applyTheme(theme);
  if (themeBtn) {
    themeBtn.addEventListener("click", () => applyTheme(theme === "dark" ? "light" : "dark"));
  }

  // -------------------------------------------------------------------------
  // 3. Crypto Helpers & Password Gate
  // -------------------------------------------------------------------------
  function hexToBytes(hex) {
    const out = new Uint8Array(hex.length / 2);
    for (let i = 0; i < out.length; i++) {
      out[i] = parseInt(hex.slice(i * 2, i * 2 + 2), 16);
    }
    return out;
  }

  function bytesToHex(buf) {
    return Array.from(new Uint8Array(buf))
      .map((b) => b.toString(16).padStart(2, "0"))
      .join("");
  }

  function b64ToBytes(b64) {
    const bin = atob(b64);
    const out = new Uint8Array(bin.length);
    for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
    return out;
  }

  async function verifyAndDecryptUrl(password) {
    const enc = new TextEncoder();
    const salt = hexToBytes(CFG.gateSaltHex);
    const pwBytes = enc.encode(password);

    const combined = new Uint8Array(salt.length + pwBytes.length);
    combined.set(salt, 0);
    combined.set(pwBytes, salt.length);
    const hashBuf = await crypto.subtle.digest("SHA-256", combined);
    const hashHex = bytesToHex(hashBuf);
    if (hashHex !== CFG.gateHashHex) {
      return null;
    }

    const ct = b64ToBytes(CFG.encryptedDownloadUrlB64);
    const dlSuffix = enc.encode(":dl");
    const dlSalt = new Uint8Array(salt.length + dlSuffix.length);
    dlSalt.set(salt, 0);
    dlSalt.set(dlSuffix, salt.length);

    const keyMat = await crypto.subtle.importKey("raw", pwBytes, "PBKDF2", false, ["deriveBits"]);
    const bits = await crypto.subtle.deriveBits(
      { name: "PBKDF2", salt: dlSalt, iterations: 100000, hash: "SHA-256" },
      keyMat,
      ct.length * 8
    );
    const ks = new Uint8Array(bits);
    const plain = new Uint8Array(ct.length);
    for (let i = 0; i < ct.length; i++) plain[i] = ct[i] ^ ks[i];
    return new TextDecoder().decode(plain);
  }

  function wireDownloadLinks(url) {
    if (!url) return;
    document.querySelectorAll(".js-dl-link").forEach((a) => {
      a.setAttribute("href", url);
      a.setAttribute("download", CFG.zipFilename || "RustPlayer.zip");
    });
  }

  const gateOverlay = document.getElementById("password-gate");
  const gateCard = document.getElementById("gate-card");
  const gateForm = document.getElementById("gate-form");
  const gateInput = document.getElementById("gate-input");
  const gateError = document.getElementById("gate-error");
  const gateSubmit = document.getElementById("gate-submit");
  const gateEye = document.getElementById("gate-eye");

  function unlockSite(downloadUrl) {
    wireDownloadLinks(downloadUrl);
    document.body.classList.remove("gated");
    if (gateOverlay) gateOverlay.classList.add("hidden");
    setTimeout(runBenchmarkRace, 260);
  }

  if (!CFG.passwordGateEnabled) {
    // Public launch mode!
    unlockSite(CFG.publicDownloadUrl);
  } else {
    const cachedUrl = sessionStorage.getItem(SESSION_KEY);
    if (cachedUrl && cachedUrl.startsWith("https://")) {
      unlockSite(cachedUrl);
    } else if (gateInput) {
      setTimeout(() => gateInput.focus(), 60);
    }
  }

  if (gateEye && gateInput) {
    gateEye.addEventListener("click", () => {
      gateInput.type = gateInput.type === "password" ? "text" : "password";
      gateInput.focus();
    });
  }

  if (gateForm && gateInput) {
    gateForm.addEventListener("submit", async (e) => {
      e.preventDefault();
      const pw = gateInput.value.trim();
      if (!pw) return;

      gateError.textContent = "";
      gateSubmit.disabled = true;
      gateSubmit.textContent = I18N[currentLang]["gate.checking"];

      try {
        const url = await verifyAndDecryptUrl(pw);
        if (url && url.startsWith("https://")) {
          sessionStorage.setItem(SESSION_KEY, url);
          unlockSite(url);
        } else {
          gateError.textContent = I18N[currentLang]["gate.wrong"];
          gateCard.classList.remove("shake");
          void gateCard.offsetWidth;
          gateCard.classList.add("shake");
          gateInput.select();
        }
      } catch {
        gateError.textContent = I18N[currentLang]["gate.wrong"];
      } finally {
        gateSubmit.disabled = false;
        gateSubmit.textContent = I18N[currentLang]["gate.submit"];
      }
    });
  }

  // Populate config labels
  if (CFG.version) {
    document.querySelectorAll(".js-ver").forEach((el) => {
      if (el.textContent.includes("Windows")) {
        el.textContent = `${CFG.version} · Windows x64`;
      } else {
        el.textContent = CFG.version;
      }
    });
  }
  if (CFG.zipFilename) {
    document.querySelectorAll(".js-zip-name").forEach((el) => (el.textContent = CFG.zipFilename));
  }
  if (CFG.zipSha256) {
    document.querySelectorAll(".js-sha").forEach((el) => (el.textContent = CFG.zipSha256));
  }

  // -------------------------------------------------------------------------
  // 4. Cursor Dot Spotlight & 3D Hero Card Tilt
  // -------------------------------------------------------------------------
  if (window.matchMedia("(pointer: fine)").matches) {
    document.documentElement.setAttribute("data-motion", "1");
    window.addEventListener(
      "pointermove",
      (e) => {
        document.documentElement.style.setProperty("--mx", `${e.clientX}px`);
        document.documentElement.style.setProperty("--my", `${e.clientY}px`);
      },
      { passive: true }
    );
  }

  const heroCard = document.getElementById("hero-card");
  if (heroCard && window.matchMedia("(pointer: fine)").matches) {
    const stage = heroCard.parentElement;
    stage.addEventListener("pointermove", (e) => {
      const r = stage.getBoundingClientRect();
      const x = (e.clientX - r.left) / r.width - 0.5;
      const y = (e.clientY - r.top) / r.height - 0.5;
      heroCard.style.transform = `rotateX(${(-y * 8).toFixed(2)}deg) rotateY(${(x * 10).toFixed(2)}deg)`;
    });
    stage.addEventListener("pointerleave", () => {
      heroCard.style.transform = "rotateX(0deg) rotateY(0deg)";
    });
  }

  // -------------------------------------------------------------------------
  // 5. Tabs, Copy SHA, Benchmark Race Animation, Interactive Prompt Demo
  // -------------------------------------------------------------------------
  document.querySelectorAll(".tab-btn").forEach((btn) => {
    btn.addEventListener("click", () => {
      const id = btn.getAttribute("data-tab");
      document.querySelectorAll(".tab-btn").forEach((b) => b.classList.remove("active"));
      document.querySelectorAll(".tab-panel").forEach((p) => p.classList.remove("active"));
      btn.classList.add("active");
      const panel = document.getElementById(id);
      if (panel) panel.classList.add("active");
    });
  });

  const copyShaBtn = document.getElementById("copy-sha");
  if (copyShaBtn) {
    copyShaBtn.addEventListener("click", async () => {
      try {
        await navigator.clipboard.writeText(CFG.zipSha256 || "");
        copyShaBtn.textContent = I18N[currentLang]["common.copied"];
        setTimeout(() => {
          copyShaBtn.textContent = I18N[currentLang]["common.copy"];
        }, 1500);
      } catch {}
    });
  }

  function runBenchmarkRace() {
    const bars = document.querySelectorAll(".race-fill");
    bars.forEach((b) => {
      b.style.transition = "none";
      b.style.width = "0%";
    });
    requestAnimationFrame(() => {
      requestAnimationFrame(() => {
        bars.forEach((b) => {
          b.style.transition = "width 1.05s cubic-bezier(0.22, 1, 0.36, 1)";
          b.style.width = `${b.getAttribute("data-target")}%`;
        });
      });
    });
  }

  const replayBtn = document.getElementById("replay-race");
  if (replayBtn) replayBtn.addEventListener("click", runBenchmarkRace);

  const perfSec = document.getElementById("performance");
  if (perfSec && "IntersectionObserver" in window) {
    let racedOnce = false;
    const io = new IntersectionObserver(
      (entries) => {
        if (!racedOnce && entries.some((e) => e.isIntersecting) && !document.body.classList.contains("gated")) {
          racedOnce = true;
          runBenchmarkRace();
        }
      },
      { threshold: 0.25 }
    );
    io.observe(perfSec);
  }

  // Interactive Prompt Sidebar Demo
  let demoSec = 5055.4; // 01:24:15.40
  const demoClock = document.getElementById("demo-clock");
  const demoArea = document.getElementById("demo-textarea");
  const demoInsert = document.getElementById("demo-insert");
  const demoCopy = document.getElementById("demo-copy");

  function formatTs(s) {
    const totalCs = Math.round(s * 100);
    const cs = totalCs % 100;
    const totalS = Math.floor(totalCs / 100);
    const sec = totalS % 60;
    const totalM = Math.floor(totalS / 60);
    const min = totalM % 60;
    const hr = Math.floor(totalM / 60);
    const pad = (n) => String(n).padStart(2, "0");
    return `${pad(hr)}:${pad(min)}:${pad(sec)}.${pad(cs)}`;
  }

  setInterval(() => {
    demoSec += 0.1;
    if (demoClock) demoClock.textContent = formatTs(demoSec);
  }, 100);

  if (demoInsert && demoArea) {
    demoInsert.addEventListener("click", () => {
      const ts = formatTs(demoSec);
      const cur = demoArea.value;
      const prefix = cur.length > 0 && !cur.endsWith("\n") ? "\n" : "";
      demoArea.value = `${cur}${prefix}[${ts}] `;
      demoArea.focus();
      demoArea.scrollTop = demoArea.scrollHeight;
    });
  }

  if (demoCopy && demoArea) {
    demoCopy.addEventListener("click", async () => {
      try {
        await navigator.clipboard.writeText(demoArea.value);
        demoCopy.textContent = I18N[currentLang]["common.copied"];
        setTimeout(() => {
          demoCopy.textContent = I18N[currentLang]["common.copy"];
        }, 1500);
      } catch {}
    });
  }

  // Scroll-spy for sticky section nav
  const navLinks = Array.from(document.querySelectorAll(".sec-nav a"));
  const sections = navLinks
    .map((a) => document.querySelector(a.getAttribute("href")))
    .filter(Boolean);

  if (sections.length && "IntersectionObserver" in window) {
    const spy = new IntersectionObserver(
      (entries) => {
        entries.forEach((entry) => {
          if (entry.isIntersecting) {
            const id = `#${entry.target.id}`;
            navLinks.forEach((a) => a.classList.toggle("active", a.getAttribute("href") === id));
          }
        });
      },
      { rootMargin: "-25% 0px -65% 0px" }
    );
    sections.forEach((s) => spy.observe(s));
  }

  // Initialize language on load
  applyLang(currentLang);
})();
