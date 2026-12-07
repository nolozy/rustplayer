(() => {
  const CFG = window.SITE_CONFIG || {};
  const SESSION_KEY = "rustplayer_preview_unlocked_url_v2";

  // -------------------------------------------------------------------------
  // 1. Bilingual Dictionary (Japanese default / English switch)
  // -------------------------------------------------------------------------
  const I18N = {
    ja: {
      "gate.title": "テスター限定プレビュー",
      "gate.desc":
        "共有されたパスワードを入力すると、ホームページの閲覧と Windows 版テストビルドのダウンロードが可能になります。",
      "gate.submit": "ロックを解除して開く ↗",
      "gate.wrong": "パスワードが正しくありません。もう一度ご確認ください。",
      "gate.checking": "確認中...",
      "nav.bench": "実測比較",
      "nav.features": "機能",
      "nav.studio": "スタジオ体験",
      "nav.install": "導入手順",
      "nav.shortcuts": "操作キー",
      "nav.dl": "Download",
      "hero.title": '14GBの長尺動画も、<br /><span class="serif-it">effortless</span> に即再生。',
      "hero.sub":
        "9時間超・14.3GB の長尺 MP4 でも、独自 0.2MB 遅延インデックスで Windows 標準プレーヤーの約半分のメモリ消費を実現。動画の上に UI を一切重ねない純ネイティブ設計。",
      "hero.dlBtn": "Windows版をダウンロード (v0.4.0)",
      "hero.studioBtn": "ライブデモを試す →",
      "hero.offline": "完全ローカル動作",
      "kpi.vct": "14.3GB / 9.4h MP4 再生時",
      "kpi.std": "通常 1080p 動画再生時",
      "kpi.idle": "起動待機時 (CPU 0.0%)",
      "kpi.idx": "9.4時間 MP4 遅延インデックス",
      "bench.title": '長尺タイムラインのための<span class="serif-it">軽さ</span>。',
      "bench.desc":
        "9時間24分（14.3 GB / 1080p60）の実配信アーカイブでタスクマネージャーを同時計測。54 MB の巨大 moov ボックス（フレーム索引）をメモリ展開しない独自ストリームで圧倒的な軽さを実現。",
      "bench.replay": "もう一度再生 ↻",
      "bench.wmp": "Windows メディア プレーヤー",
      "bench.pv": "Windows フォト ビューアー",
      "bench.note":
        "通常のプレーヤーは長尺 MP4 を開くだけで約 140 MB のシーク表を RAM に展開します。RustPlayer は約 0.2 MB のチェックポイントから必要分だけストリーミングします。",
      "feat.title": '無駄を削いだ、<span class="serif-it">設計精度</span>。',
      "cat.all": "すべて",
      "f1.t": "長尺 MP4 遅延ストリーミング",
      "f1.d": "巨大な moov を持つ配信アーカイブを自動で遅延解析。5時間地点へのシークも一瞬で完了し、RAM を圧迫しません。",
      "f2.t": "動画の上に UI を重ねない",
      "f2.d": "シークバーやボタンはすべて下ドックへ完全分離。映像の端1ピクセルまで邪魔しない集中できる視聴体験。",
      "f3.t": "時刻挿入＆動画パス付きコピー",
      "f3.d": "Tab で開閉する右プロンプト欄。日本語 IME 変換確定の誤改行を防ぎ、コピー時は1行目に動画フルパスを自動付与。",
      "f4.t": "同フォルダ別動画のメモ参照",
      "f4.d": "別動画を再生したまま、同フォルダ内にある他動画のプロンプトをタブ切替で閲覧＆1クリックコピー可能。",
      "f5.t": "1時間超え表示＆コマ送り",
      "f5.d": "長尺でも崩れない動的 H:MM:SS シークバー。±5秒/±1秒スキップ、前後1フレーム送り、0.25x〜3.0x 倍速、A-Bループ対応。",
      "f6.t": "GPU デコード＆既定アプリ対応",
      "f6.d": "libmpv + D3D11VA で省電力再生。Explorer や rustyfiles の「プログラムから開く」・Windows「既定のアプリ」にも登録可能。",
      "studio.title": 'ワークフローを<span class="serif-it">ライブ</span>体験。',
      "studio.desc":
        "左インスペクターで動画プリセットやディザーウェーブ配色を切り替え、右ステージで「時刻を挿入」「同フォルダ参照」「動画パス付きコピー」をそのまま試せます。",
      "studio.waveBtn": "✦ Pixel Dither Wave を再生",
      "studio.tabCur": "この動画",
      "studio.tabOth": "同フォルダ (2)",
      "studio.insert": "時刻を挿入",
      "studio.copy": "コピー",
      "inst.title": '<span class="serif-it">3ステップ</span>ですぐに試せます。',
      "inst.s1t": "ZIP をダウンロード＆展開",
      "inst.s1d": "RustPlayer-v0.4.0-win-x64.zip を任意のフォルダへ展開してください。RustPlayer.exe と libmpv-2.dll は必ず同じフォルダに置きます。",
      "inst.s2t": "SmartScreen の警告を通過",
      "inst.s2d": "未署名ビルドのため「Windows によって PC が保護されました」と表示された場合は「詳細情報」→「実行」をクリックしてください。",
      "inst.s3t": "ドロップ再生＆既定アプリ登録",
      "inst.s3d": "動画ファイルをそのままドロップして再生。右下「•••」メニューから Explorer / rustyfiles の「プログラムから開く」にも登録できます。",
      "dl.sub": "Windows 10 / 11 (x64) · Portable ZIP (47.9 MB) · RustPlayer.exe + libmpv-2.dll + README.txt",
      "dl.cta": "ZIP をダウンロード (47.9 MB) ↓",
      "common.copy": "コピー",
      "common.copied": "コピー完了 ✓",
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
      "footer.top": "Top ↑",
      "footer.dl": "Download",
    },
    en: {
      "gate.title": "Private Tester Preview",
      "gate.desc":
        "Enter the shared access password to unlock the homepage and download the Windows preview build.",
      "gate.submit": "Unlock & Enter ↗",
      "gate.wrong": "Incorrect password. Please check and try again.",
      "gate.checking": "Verifying...",
      "nav.bench": "Benchmark",
      "nav.features": "Features",
      "nav.studio": "Live Studio",
      "nav.install": "Install",
      "nav.shortcuts": "Shortcuts",
      "nav.dl": "Download",
      "hero.title": 'Play 14GB footage<br />with <span class="serif-it">effortless</span> speed.',
      "hero.sub":
        "Zero Electron. Streams 9+ hour, 14.3GB MP4 recordings using a 0.2MB lazy index—cutting memory nearly in half compared to Windows Media Player. Zero UI over your video.",
      "hero.dlBtn": "Download for Windows (v0.4.0)",
      "hero.studioBtn": "Try Live Studio →",
      "hero.offline": "100% Offline",
      "kpi.vct": "14.3GB / 9.4h MP4 Playback",
      "kpi.std": "Standard 1080p Playback",
      "kpi.idle": "Idle Standby (0.0% CPU)",
      "kpi.idx": "Lazy Index for 9.4h MP4",
      "bench.title": 'Built for <span class="serif-it">massive</span> timelines.',
      "bench.desc":
        "Measured side-by-side in Windows Task Manager on a real 9h 24m (14.3 GB, 1080p60) recording. Streaming packets on demand without expanding the 54 MB moov box cuts RAM nearly in half.",
      "bench.replay": "Replay bars ↻",
      "bench.wmp": "Windows Media Player",
      "bench.pv": "Windows Photos Viewer",
      "bench.note":
        "Conventional players expand a 54 MB moov atom into ~140 MB of RAM on open. RustPlayer reads a 0.2 MB sparse checkpoint index and streams frames on demand.",
      "feat.title": 'Every pixel, <span class="serif-it">intentional</span>.',
      "cat.all": "All",
      "f1.t": "Lazy MP4 Streaming Engine",
      "f1.d": "Automatically engages on MP4s with >= 2 MB moov atoms. Jump straight to hour 5 instantaneously without loading huge seek tables.",
      "f2.t": "Zero UI Overlaid on Video",
      "f2.d": "Controls live cleanly in the flat bottom dock—never obscuring a single pixel of your footage.",
      "f3.t": "Path-Prefixed Timestamp Prompts",
      "f3.d": "Toggleable sidebar (Tab) with Ctrl+T timestamp insertion, Japanese IME safety, and automatic full file path on line 1 when copying.",
      "f4.t": "Sibling Folder Prompt Viewer",
      "f4.d": "View and copy saved prompts from other videos in the same folder without interrupting your current video.",
      "f5.t": "Multi-Hour H:MM:SS & Frame Step",
      "f5.d": "Dynamic H:MM:SS seekbar, ±5s / ±1s skips, single-frame step (, / .), 0.25x–3.0x speed, and A-B loop.",
      "f6.t": "D3D11VA & Windows Default Apps",
      "f6.d": "Hardware-accelerated decoding via libmpv plus native HKCU registration for Explorer, rustyfiles Open With, and Windows Default Apps.",
      "studio.title": 'Experience the <span class="serif-it">workflow</span> live.',
      "studio.desc":
        "Switch presets and Bayer dither palettes on the left, then test live timestamp insertion, folder prompt viewing, and path-prefixed copy on the right stage.",
      "studio.waveBtn": "✦ Trigger Pixel Dither Wave",
      "studio.tabCur": "Current Video",
      "studio.tabOth": "Same Folder (2)",
      "studio.insert": "Insert Time",
      "studio.copy": "Copy",
      "inst.title": 'Ready in <span class="serif-it">three</span> steps.',
      "inst.s1t": "Download & Extract ZIP",
      "inst.s1d": "Extract RustPlayer-v0.4.0-win-x64.zip anywhere. Keep RustPlayer.exe and libmpv-2.dll in the same folder.",
      "inst.s2t": "Get Past SmartScreen",
      "inst.s2d": 'Because preview builds are unsigned, click "More info" → "Run anyway" if Windows SmartScreen prompts on first launch.',
      "inst.s3t": "Drop Video & Register Default App",
      "inst.s3d": "Drag & drop any video to play immediately. Register into Windows Open With & Default Apps from the bottom-right ••• menu.",
      "dl.sub": "Windows 10 / 11 (x64) · Portable ZIP (47.9 MB) · RustPlayer.exe + libmpv-2.dll + README.txt",
      "dl.cta": "Download ZIP (47.9 MB) ↓",
      "common.copy": "Copy",
      "common.copied": "Copied ✓",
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
      "footer.top": "Top ↑",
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
      const k = el.getAttribute("data-i18n");
      if (dict[k] !== undefined) el.textContent = dict[k];
    });
    document.querySelectorAll("[data-i18n-html]").forEach((el) => {
      const k = el.getAttribute("data-i18n-html");
      if (dict[k] !== undefined) el.innerHTML = dict[k];
    });
    document.querySelectorAll(".js-lang-toggle").forEach((b) => {
      b.textContent = lang === "ja" ? "EN" : "日本語";
    });
    const cmpGif = document.getElementById("comparison-gif");
    if (cmpGif) {
      cmpGif.src =
        lang === "en"
          ? "assets/rustplayer_comparison_10s_en.gif"
          : "assets/rustplayer_comparison_10s_ja.gif";
      cmpGif.alt =
        lang === "en"
          ? "Video Player Resource Comparison (10s)"
          : "動画プレーヤー リソース比較 (10秒)";
    }
  }

  document.querySelectorAll(".js-lang-toggle").forEach((b) => {
    b.addEventListener("click", () => applyLang(currentLang === "ja" ? "en" : "ja"));
  });

  // -------------------------------------------------------------------------
  // 2. Real 4x4 Bayer Ordered Pixel-Dither Wave Engine
  //    (Inspired by uxpilot.ai/labs/pixel-art-ui/pixel-dither-waves)
  // -------------------------------------------------------------------------
  const BAYER4 = [
    [0, 8, 2, 10],
    [12, 4, 14, 6],
    [3, 11, 1, 9],
    [15, 7, 13, 5],
  ];

  const PALETTES = {
    lime: [
      [11, 13, 16],
      [6, 78, 59],
      [16, 185, 129],
      [52, 211, 153],
      [204, 255, 0],
    ],
    cyan: [
      [11, 13, 16],
      [12, 74, 110],
      [14, 165, 233],
      [52, 211, 153],
      [167, 243, 208],
    ],
    sunset: [
      [11, 13, 16],
      [79, 70, 229],
      [236, 72, 153],
      [52, 211, 153],
      [204, 255, 0],
    ],
  };

  function startHorizonDither(canvas, paletteKeyFn, pixelSize = 5) {
    if (!canvas) return;
    const ctx = canvas.getContext("2d", { alpha: true });
    let w = 0;
    let h = 0;
    let img = null;
    let mouseX = 0.5;

    function resize() {
      const rect = canvas.getBoundingClientRect();
      w = Math.max(40, Math.floor(rect.width / pixelSize));
      h = Math.max(24, Math.floor(rect.height / pixelSize));
      canvas.width = w;
      canvas.height = h;
      img = ctx.createImageData(w, h);
    }
    resize();
    window.addEventListener("resize", resize);
    window.addEventListener(
      "pointermove",
      (e) => {
        mouseX = e.clientX / Math.max(1, window.innerWidth);
      },
      { passive: true }
    );

    let t = 0;
    function frame() {
      if (w > 0 && h > 0 && img) {
        t += 0.022;
        const pal = PALETTES[paletteKeyFn()] || PALETTES.lime;
        const data = img.data;
        const maxIdx = pal.length - 1;
        for (let y = 0; y < h; y++) {
          const ny = y / h; // 0 top -> 1 bottom
          for (let x = 0; x < w; x++) {
            const nx = x / w;
            const wave =
              0.52 +
              0.16 * Math.sin(nx * 6.5 + t + mouseX * 2.2) +
              0.1 * Math.cos(nx * 11.2 - t * 1.45) +
              0.06 * Math.sin((nx + ny) * 9.0 + t * 0.8);
            const raw = Math.max(0, Math.min(1, (ny - (1 - wave)) * 2.15));
            const threshold = (BAYER4[y & 3][x & 3] + 0.5) / 16.0;
            const scaled = raw * maxIdx;
            const baseIdx = Math.floor(scaled);
            const frac = scaled - baseIdx;
            const ci = Math.min(maxIdx, baseIdx + (frac > threshold ? 1 : 0));
            const off = (y * w + x) * 4;
            if (ci === 0) {
              data[off + 3] = 0;
            } else {
              const col = pal[ci];
              data[off] = col[0];
              data[off + 1] = col[1];
              data[off + 2] = col[2];
              data[off + 3] = 240;
            }
          }
        }
        ctx.putImageData(img, 0, 0);
      }
      requestAnimationFrame(frame);
    }
    requestAnimationFrame(frame);
  }

  // On-demand sweeping Bayer Pixel-Dither Wave inside the Studio Workbench
  let activePalette = "lime";
  const wbCanvas = document.getElementById("wb-wave-canvas");
  let wbSweep = -1;

  function triggerWorkbenchWave() {
    if (!wbCanvas) return;
    wbSweep = 0;
    const ctx = wbCanvas.getContext("2d", { alpha: true });
    const rect = wbCanvas.getBoundingClientRect();
    const ps = 6;
    const w = Math.max(32, Math.floor(rect.width / ps));
    const h = Math.max(24, Math.floor(rect.height / ps));
    wbCanvas.width = w;
    wbCanvas.height = h;
    const img = ctx.createImageData(w, h);
    const pal = PALETTES[activePalette] || PALETTES.lime;

    function step() {
      wbSweep += 0.048;
      if (wbSweep > 1.45) {
        ctx.clearRect(0, 0, w, h);
        wbSweep = -1;
        return;
      }
      const data = img.data;
      const maxIdx = pal.length - 1;
      for (let y = 0; y < h; y++) {
        const ny = y / h;
        for (let x = 0; x < w; x++) {
          const nx = x / w;
          const front = nx * 0.78 + ny * 0.22 + 0.06 * Math.sin(ny * 10 + wbSweep * 8);
          const dist = Math.abs(front - wbSweep);
          const band = Math.max(0, 1 - dist / 0.26);
          const threshold = (BAYER4[y & 3][x & 3] + 0.5) / 16.0;
          const off = (y * w + x) * 4;
          if (band <= 0.04) {
            data[off + 3] = 0;
          } else {
            const scaled = band * maxIdx;
            const base = Math.floor(scaled);
            const ci = Math.min(maxIdx, base + (scaled - base > threshold ? 1 : 0));
            if (ci === 0) {
              data[off + 3] = 0;
            } else {
              const col = pal[ci];
              data[off] = col[0];
              data[off + 1] = col[1];
              data[off + 2] = col[2];
              data[off + 3] = 215;
            }
          }
        }
      }
      ctx.putImageData(img, 0, 0);
      requestAnimationFrame(step);
    }
    requestAnimationFrame(step);
  }

  // Randomized full-screen multi-source Bayer pixel-dither wave field for the password gate
  function startRandomGateDither(canvas, pixelSize = 6) {
    if (!canvas) return;
    const ctx = canvas.getContext("2d", { alpha: true });
    let w = 0;
    let h = 0;
    let img = null;

    function resize() {
      const rect = canvas.getBoundingClientRect();
      w = Math.max(48, Math.floor(rect.width / pixelSize));
      h = Math.max(32, Math.floor(rect.height / pixelSize));
      canvas.width = w;
      canvas.height = h;
      img = ctx.createImageData(w, h);
    }
    resize();
    window.addEventListener("resize", resize);

    // Random drifting wave emitters + random expanding ripple pulses across the whole screen
    const emitters = Array.from({ length: 5 }, () => ({
      x: Math.random(),
      y: Math.random(),
      vx: (Math.random() - 0.5) * 0.0045,
      vy: (Math.random() - 0.5) * 0.0045,
      freq: 10 + Math.random() * 14,
      speed: 0.04 + Math.random() * 0.06,
      phase: Math.random() * Math.PI * 2,
    }));

    const bursts = [];
    function spawnBurst() {
      bursts.push({
        x: 0.08 + Math.random() * 0.84,
        y: 0.08 + Math.random() * 0.84,
        r: 0,
        speed: 0.008 + Math.random() * 0.011,
        width: 0.07 + Math.random() * 0.08,
        life: 1.0,
      });
      if (bursts.length > 5) bursts.shift();
    }
    spawnBurst();
    spawnBurst();

    let t = Math.random() * 100;
    let nextBurstAt = 40;
    let frameCount = 0;

    const overlayEl = document.getElementById("password-gate");
    function frame() {
      // Pause animation once the gate is unlocked to save 100% CPU
      if (overlayEl && overlayEl.classList.contains("hidden")) {
        return;
      }
      if (w > 0 && h > 0 && img) {
        t += 0.025;
        frameCount++;
        if (frameCount >= nextBurstAt) {
          spawnBurst();
          nextBurstAt = frameCount + 45 + Math.floor(Math.random() * 75);
        }

        for (const em of emitters) {
          em.x += em.vx;
          em.y += em.vy;
          if (em.x < 0.05 || em.x > 0.95) em.vx *= -1;
          if (em.y < 0.05 || em.y > 0.95) em.vy *= -1;
          em.phase += em.speed;
        }
        for (let i = bursts.length - 1; i >= 0; i--) {
          bursts[i].r += bursts[i].speed;
          bursts[i].life -= 0.009;
          if (bursts[i].life <= 0) bursts.splice(i, 1);
        }

        const pal = PALETTES.lime;
        const maxIdx = pal.length - 1;
        const data = img.data;
        const aspect = w / Math.max(1, h);

        for (let y = 0; y < h; y++) {
          const ny = y / h;
          const bRow = BAYER4[y & 3];
          for (let x = 0; x < w; x++) {
            const nx = x / w;
            let field = 0;

            // Organic interference from randomly drifting wave sources
            for (let i = 0; i < emitters.length; i++) {
              const em = emitters[i];
              const dx = (nx - em.x) * aspect;
              const dy = ny - em.y;
              const d = Math.sqrt(dx * dx + dy * dy);
              field += Math.sin(d * em.freq - em.phase) * Math.exp(-d * 1.65);
            }

            // Random expanding circular pixel ripples
            let burstBoost = 0;
            for (let i = 0; i < bursts.length; i++) {
              const b = bursts[i];
              const dx = (nx - b.x) * aspect;
              const dy = ny - b.y;
              const d = Math.sqrt(dx * dx + dy * dy);
              const ring = Math.max(0, 1 - Math.abs(d - b.r) / b.width);
              burstBoost += ring * b.life * 0.95;
            }

            const raw = Math.max(0, Math.min(1, field * 0.34 + 0.14 + burstBoost));
            const threshold = (bRow[x & 3] + 0.5) / 16.0;
            const scaled = raw * maxIdx;
            const baseIdx = Math.floor(scaled);
            const ci = Math.min(maxIdx, baseIdx + (scaled - baseIdx > threshold ? 1 : 0));
            const off = (y * w + x) * 4;
            if (ci === 0) {
              data[off + 3] = 0;
            } else {
              const col = pal[ci];
              data[off] = col[0];
              data[off + 1] = col[1];
              data[off + 2] = col[2];
              data[off + 3] = 225;
            }
          }
        }
        ctx.putImageData(img, 0, 0);
      }
      requestAnimationFrame(frame);
    }
    requestAnimationFrame(frame);
  }

  startHorizonDither(document.getElementById("hero-dither-canvas"), () => activePalette, 5);
  startHorizonDither(document.getElementById("footer-dither-canvas"), () => activePalette, 5);
  startRandomGateDither(document.getElementById("gate-dither-canvas"), 6);

  // -------------------------------------------------------------------------
  // 3. Crypto Helpers & Password Gate (SHA-256 + PBKDF2 Encrypted URL)
  // -------------------------------------------------------------------------
  function hexToBytes(hex) {
    const out = new Uint8Array(hex.length / 2);
    for (let i = 0; i < out.length; i++) out[i] = parseInt(hex.slice(i * 2, i * 2 + 2), 16);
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
    const hashHex = bytesToHex(await crypto.subtle.digest("SHA-256", combined));
    if (hashHex !== CFG.gateHashHex) return null;

    const ct = b64ToBytes(CFG.encryptedDownloadUrlB64);
    const suffix = enc.encode(":dl");
    const dlSalt = new Uint8Array(salt.length + suffix.length);
    dlSalt.set(salt, 0);
    dlSalt.set(suffix, salt.length);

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

  function unlockSite(url) {
    wireDownloadLinks(url);
    document.body.classList.remove("gated");
    if (gateOverlay) gateOverlay.classList.add("hidden");
    setTimeout(runBenchmarkRace, 260);
  }

  if (!CFG.passwordGateEnabled) {
    unlockSite(CFG.publicDownloadUrl);
  } else {
    const cached = sessionStorage.getItem(SESSION_KEY);
    if (cached && cached.startsWith("https://")) {
      unlockSite(cached);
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

  if (CFG.zipFilename) {
    document.querySelectorAll(".js-zip-name").forEach((el) => (el.textContent = CFG.zipFilename));
  }
  if (CFG.zipSha256) {
    document.querySelectorAll(".js-sha").forEach((el) => (el.textContent = CFG.zipSha256));
  }

  // -------------------------------------------------------------------------
  // 4. Benchmark Race Bars, Inspora Filter Pills, & Interactive Studio
  // -------------------------------------------------------------------------
  function runBenchmarkRace() {
    const bars = document.querySelectorAll(".race-bar");
    bars.forEach((b) => {
      b.style.transition = "none";
      b.style.width = "0%";
    });
    requestAnimationFrame(() => {
      requestAnimationFrame(() => {
        bars.forEach((b) => {
          b.style.transition = "width 1s cubic-bezier(0.22, 1, 0.36, 1)";
          b.style.width = `${b.getAttribute("data-target")}%`;
        });
      });
    });
  }

  const replayBtn = document.getElementById("replay-race");
  if (replayBtn) replayBtn.addEventListener("click", runBenchmarkRace);

  const benchSec = document.getElementById("benchmark");
  if (benchSec && "IntersectionObserver" in window) {
    let raced = false;
    new IntersectionObserver(
      (entries) => {
        if (!raced && entries.some((e) => e.isIntersecting) && !document.body.classList.contains("gated")) {
          raced = true;
          runBenchmarkRace();
        }
      },
      { threshold: 0.2 }
    ).observe(benchSec);
  }

  // Inspora Category Filter Pills
  document.querySelectorAll("[data-filter]").forEach((pill) => {
    pill.addEventListener("click", () => {
      const cat = pill.getAttribute("data-filter");
      document.querySelectorAll("[data-filter]").forEach((p) => p.classList.remove("active"));
      pill.classList.add("active");
      document.querySelectorAll(".feat-card").forEach((card) => {
        const match = cat === "all" || card.getAttribute("data-cat") === cat;
        card.classList.toggle("filtered-out", !match);
      });
    });
  });

  // Studio Workbench Scenarios & Interactive Prompt Pad
  const SCENARIOS = {
    vct: {
      left: "● LIVE STAGE · D3D11VA + LAZY MP4",
      right: "RAM 154.3 MB · INDEX 0.2 MB",
      res: "1920×1080 · 60fps · 9h 24m",
      path: "D:\\video\\VCTJP\\2027_VCT_Playoffs_Day5.mp4",
      tab: "cur",
    },
    std: {
      left: "● LIVE STAGE · DIRECT LIBMPV",
      right: "RAM 125.7 MB · CPU 0.19%",
      res: "1920×1080 · 30fps · 00:10",
      path: "D:\\video\\clips\\highlight_take04.mp4",
      tab: "cur",
    },
    idle: {
      left: "● STANDBY · ZERO POLLING",
      right: "RAM 54.1 MB · CPU 0.00%",
      res: "READY · DROP VIDEO",
      path: "D:\\video\\VCTJP\\2027_VCT_Playoffs_Day5.mp4",
      tab: "cur",
    },
    folder: {
      left: "● SIBLING FOLDER NOTES VIEWER",
      right: "2 OTHER VIDEOS WITH PROMPTS",
      res: "1920×1080 · 60fps",
      path: "D:\\video\\VCTJP\\2027_VCT_Playoffs_Day5.mp4",
      tab: "oth",
    },
  };

  let curScenario = "vct";
  let wbTab = "cur";
  let curPromptText = "[01:24:10.25] ここでテンポを上げてズーム演出";
  const OTHER_FOLDER_PROMPTS =
    "D:\\video\\VCTJP\\2027_VCT_Playoffs_Day4.mp4\n[00:42:18.10] クラッチシーンをスローで強調\n\nD:\\video\\VCTJP\\2027_VCT_Playoffs_Day3.mp4\n[02:11:05.50] マップ切替前の実況カットを使用";

  const wbLeft = document.getElementById("wb-status-left");
  const wbRight = document.getElementById("wb-status-right");
  const wbRes = document.getElementById("wb-res-tag");
  const wbPath = document.getElementById("wb-filepath");
  const wbArea = document.getElementById("wb-textarea");
  const wbTabCur = document.getElementById("wb-tab-cur");
  const wbTabOth = document.getElementById("wb-tab-oth");
  const wbClock = document.getElementById("wb-clock");
  const wbInsert = document.getElementById("wb-insert");
  const wbCopy = document.getElementById("wb-copy");

  function setWbTab(tab) {
    if (wbTab === "cur" && wbArea) curPromptText = wbArea.value;
    wbTab = tab;
    if (wbTabCur) wbTabCur.classList.toggle("active", tab === "cur");
    if (wbTabOth) wbTabOth.classList.toggle("active", tab === "oth");
    if (wbArea) {
      if (tab === "cur") {
        wbArea.readOnly = false;
        wbArea.value = curPromptText;
      } else {
        wbArea.readOnly = true;
        wbArea.value = OTHER_FOLDER_PROMPTS;
      }
    }
  }

  document.querySelectorAll(".wb-preset").forEach((btn) => {
    btn.addEventListener("click", () => {
      curScenario = btn.getAttribute("data-scenario");
      const s = SCENARIOS[curScenario];
      document.querySelectorAll(".wb-preset").forEach((b) => b.classList.remove("active"));
      btn.classList.add("active");
      if (wbLeft) wbLeft.textContent = s.left;
      if (wbRight) wbRight.textContent = s.right;
      if (wbRes) wbRes.textContent = s.res;
      if (wbPath) wbPath.textContent = s.path;
      setWbTab(s.tab);
      triggerWorkbenchWave();
    });
  });

  document.querySelectorAll(".wb-swatch").forEach((sw) => {
    sw.addEventListener("click", () => {
      activePalette = sw.getAttribute("data-palette");
      document.querySelectorAll(".wb-swatch").forEach((b) => b.classList.remove("active"));
      sw.classList.add("active");
      triggerWorkbenchWave();
    });
  });

  const fireWaveBtn = document.getElementById("wb-fire-wave");
  if (fireWaveBtn) fireWaveBtn.addEventListener("click", triggerWorkbenchWave);
  if (wbTabCur) wbTabCur.addEventListener("click", () => setWbTab("cur"));
  if (wbTabOth) wbTabOth.addEventListener("click", () => setWbTab("oth"));

  let demoSec = 5055.4;
  function fmtTs(s) {
    const cs = Math.round(s * 100);
    const c = cs % 100;
    const ts = Math.floor(cs / 100);
    const sec = ts % 60;
    const tm = Math.floor(ts / 60);
    const min = tm % 60;
    const hr = Math.floor(tm / 60);
    const p = (n) => String(n).padStart(2, "0");
    return `${p(hr)}:${p(min)}:${p(sec)}.${p(c)}`;
  }

  setInterval(() => {
    demoSec += 0.1;
    if (wbClock) wbClock.textContent = fmtTs(demoSec);
  }, 100);

  if (wbInsert && wbArea) {
    wbInsert.addEventListener("click", () => {
      if (wbTab !== "cur") setWbTab("cur");
      const ts = fmtTs(demoSec);
      const cur = wbArea.value;
      const pre = cur.length > 0 && !cur.endsWith("\n") ? "\n" : "";
      wbArea.value = `${cur}${pre}[${ts}] `;
      curPromptText = wbArea.value;
      wbArea.focus();
      wbArea.scrollTop = wbArea.scrollHeight;
    });
  }

  if (wbCopy && wbArea) {
    wbCopy.addEventListener("click", async () => {
      const payload =
        wbTab === "cur"
          ? `${SCENARIOS[curScenario].path}\n${wbArea.value}`
          : wbArea.value;
      try {
        await navigator.clipboard.writeText(payload);
        wbCopy.textContent = I18N[currentLang]["common.copied"];
        triggerWorkbenchWave();
        setTimeout(() => {
          wbCopy.textContent = I18N[currentLang]["studio.copy"];
        }, 1500);
      } catch {}
    });
  }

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

  // Init language
  applyLang(currentLang);
})();
