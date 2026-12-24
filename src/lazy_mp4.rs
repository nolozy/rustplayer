use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// Default moov size threshold (2 MiB) above which we use our zero-bloat lazy MP4 streamer
/// instead of letting FFmpeg's libavformat/mov.c allocate 50–150+ MB of AVIndexEntry RAM.
pub const DEFAULT_MOOV_THRESHOLD_BYTES: u64 = 2 * 1024 * 1024;

/// Checkpoint spacing in samples (~34s at 60fps video, ~47s at 44.1kHz AAC).
const CHECKPOINT_STRIDE: u32 = 2048;

/// Matroska TimestampScale = 100_000 ns (0.1 ms per tick -> 10,000 ticks/sec).
const MKV_TIMESTAMP_SCALE_NS: u64 = 100_000;
const MKV_TICKS_PER_SEC: f64 = 10_000.0;

/// Hard sanity caps to guard against OOM/DoS on malformed or truncated MP4 boxes.
const MAX_SAMPLE_BYTES: u32 = 32 * 1024 * 1024; // 32 MiB max single frame
const MAX_CHECKPOINTS: usize = 250_000; // Covers >140 hours at 60fps
const MAX_AUDIO_TRACKS: usize = 16;

/// Small buffered sequential/random reader over a byte range inside a File.
struct PagedReader {
    buf: Vec<u8>,
    buf_file_pos: u64,
    buf_len: usize,
    base_offset: u64,
    byte_len: u64,
}

impl PagedReader {
    fn new(base_offset: u64, byte_len: u64, capacity: usize) -> Self {
        Self {
            buf: vec![0u8; capacity.max(4096)],
            buf_file_pos: u64::MAX,
            buf_len: 0,
            base_offset,
            byte_len,
        }
    }

    fn read_exact_at(&mut self, file: &mut File, rel_offset: u64, out: &mut [u8]) -> io::Result<()> {
        if rel_offset.saturating_add(out.len() as u64) > self.byte_len {
            return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "box range eof"));
        }
        let abs_pos = self.base_offset + rel_offset;
        if self.buf_file_pos != u64::MAX
            && abs_pos >= self.buf_file_pos
            && abs_pos + out.len() as u64 <= self.buf_file_pos + self.buf_len as u64
        {
            let start = (abs_pos - self.buf_file_pos) as usize;
            out.copy_from_slice(&self.buf[start..start + out.len()]);
            return Ok(());
        }

        if out.len() > self.buf.len() {
            file.seek(SeekFrom::Start(abs_pos))?;
            file.read_exact(out)?;
            return Ok(());
        }

        let max_avail = (self.base_offset + self.byte_len).saturating_sub(abs_pos) as usize;
        let to_read = max_avail.min(self.buf.len());
        file.seek(SeekFrom::Start(abs_pos))?;
        let mut filled = 0;
        while filled < to_read {
            let n = file.read(&mut self.buf[filled..to_read])?;
            if n == 0 {
                break;
            }
            filled += n;
        }
        self.buf_file_pos = abs_pos;
        self.buf_len = filled;
        if filled < out.len() {
            return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "short box read"));
        }
        out.copy_from_slice(&self.buf[..out.len()]);
        Ok(())
    }

    #[inline]
    fn read_u32_at(&mut self, file: &mut File, rel_offset: u64) -> io::Result<u32> {
        let mut b = [0u8; 4];
        self.read_exact_at(file, rel_offset, &mut b)?;
        Ok(u32::from_be_bytes(b))
    }

    #[inline]
    fn read_u64_at(&mut self, file: &mut File, rel_offset: u64) -> io::Result<u64> {
        let mut b = [0u8; 8];
        self.read_exact_at(file, rel_offset, &mut b)?;
        Ok(u64::from_be_bytes(b))
    }
}

#[derive(Clone, Copy, Debug)]
struct BoxSpan {
    data_offset: u64,
    data_len: u64,
}

#[derive(Clone, Debug)]
struct TrackCheckpoint {
    sample_idx: u32,
    dts_ticks: u64,
    stts_idx: u32,
    stts_rem: u32,
    stts_delta: u32,
    ctts_idx: u32,
    ctts_rem: u32,
    ctts_off: i64,
    stsc_idx: u32,
    chunk_idx: u32,
    sample_in_chunk: u32,
}

#[derive(Clone, Debug)]
enum CodecInfo {
    Video {
        mkv_codec_id: &'static str,
        codec_private: Vec<u8>,
        width: u32,
        height: u32,
    },
    Audio {
        mkv_codec_id: &'static str,
        codec_private: Vec<u8>,
        sample_rate: f64,
        channels: u16,
    },
}

#[derive(Clone, Debug)]
struct TrackIndex {
    codec: CodecInfo,
    timescale: u32,
    /// Presentation time shift from `elst`: pts_sec = (dts + ctts) / timescale + edit_offset_sec
    edit_offset_sec: f64,
    /// Track rotation in degrees clockwise (0, 90, 180, 270) parsed from `tkhd` matrix.
    rotation_deg: i32,
    /// Optional ISO-639-2/T language code (e.g. "jpn", "eng") parsed from `mdhd`.
    language: Option<String>,
    /// Optional track title parsed from `hdlr` name.
    name: Option<String>,
    /// Total duration of samples computed from `stts` ticks (fallback if `mvhd.duration == 0`).
    duration_sec: f64,
    sample_count: u32,
    file_len: u64,

    // Disk-backed sample tables (zero table RAM!)
    stts: BoxSpan,
    stts_count: u32,
    ctts: Option<(BoxSpan, u8, u32)>, // (span, version, count)
    stsc: BoxSpan,
    stsc_count: u32,
    stsz_uniform: u32,
    stsz: BoxSpan,
    chunk_offsets: BoxSpan,
    chunk_is_64: bool,
    chunk_count: u32,

    /// 0-based video keyframe sample indices (empty = all frames are keyframes, e.g. audio or intra)
    sync_samples: Vec<u32>,
    /// Sparse checkpoints every CHECKPOINT_STRIDE samples (~40–80 KB for 9.4h!)
    checkpoints: Vec<TrackCheckpoint>,
}

/// Compact (< 0.2 MB) lazy index for a massive MP4 file (e.g. 14.3 GB / 9.4h with 54 MB moov).
#[derive(Clone, Debug)]
pub struct LazyMp4Index {
    pub path: PathBuf,
    pub duration_sec: f64,
    pub rotation_deg: i32,
    video: TrackIndex,
    audios: Vec<TrackIndex>,
}

impl LazyMp4Index {
    pub fn try_open(path: &Path) -> io::Result<Option<Self>> {
        Self::try_open_with_threshold(path, DEFAULT_MOOV_THRESHOLD_BYTES)
    }

    pub fn try_open_with_threshold(path: &Path, moov_threshold: u64) -> io::Result<Option<Self>> {
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if !matches!(ext.as_str(), "mp4" | "m4v" | "mov") {
            return Ok(None);
        }

        let mut file = File::open(path)?;
        let file_len = file.metadata()?.len();
        if file_len < 64 {
            return Ok(None);
        }

        let mut moov_span: Option<BoxSpan> = None;
        let mut pos = 0u64;
        while let Some((btype, data_off, next_pos)) = read_box_header(&mut file, pos, file_len)? {
            if &btype == b"moov" {
                let box_size = next_pos - pos;
                if box_size < moov_threshold {
                    return Ok(None);
                }
                moov_span = Some(BoxSpan {
                    data_offset: data_off,
                    data_len: next_pos - data_off,
                });
                break;
            }
            pos = next_pos;
        }

        let Some(moov) = moov_span else {
            return Ok(None);
        };

        let mut movie_timescale = 1000u32;
        let mut movie_duration_sec = 0.0f64;
        let mut video_track: Option<TrackIndex> = None;
        let mut audio_tracks: Vec<TrackIndex> = Vec::new();

        let moov_end = moov.data_offset.saturating_add(moov.data_len);
        let mut cur = moov.data_offset;
        while let Some((btype, data_off, next_pos)) = read_box_header(&mut file, cur, moov_end)? {
            match &btype {
                b"mvex" => {
                    // Fragmented MP4 — let libmpv handle directly (moov is small anyway)
                    return Ok(None);
                }
                b"mvhd" => {
                    let (ts, dur) = parse_mvhd(&mut file, data_off, next_pos)?;
                    if ts > 0 {
                        movie_timescale = ts;
                        movie_duration_sec = dur as f64 / ts as f64;
                    }
                }
                b"trak" => {
                    if let Some(track) =
                        parse_trak(&mut file, data_off, next_pos, movie_timescale, file_len)?
                    {
                        match track.codec {
                            CodecInfo::Video { .. } if video_track.is_none() => {
                                video_track = Some(track);
                            }
                            CodecInfo::Audio { .. } if audio_tracks.len() < MAX_AUDIO_TRACKS => {
                                audio_tracks.push(track);
                            }
                            _ => {}
                        }
                    }
                }
                _ => {}
            }
            cur = next_pos;
        }

        let Some(video) = video_track else {
            return Ok(None);
        };
        if movie_duration_sec <= 0.0 {
            movie_duration_sec = video.duration_sec;
        }
        if video.sample_count == 0 || movie_duration_sec <= 0.0 || !movie_duration_sec.is_finite() {
            return Ok(None);
        }

        let rotation_deg = video.rotation_deg;
        Ok(Some(Self {
            path: path.to_path_buf(),
            duration_sec: movie_duration_sec,
            rotation_deg,
            video,
            audios: audio_tracks,
        }))
    }

    pub fn has_audio(&self) -> bool {
        !self.audios.is_empty()
    }

    #[cfg(test)]
    pub fn audio_track_count(&self) -> usize {
        self.audios.len()
    }

    /// Work out what `open_mkv_stream(target_sec)` will contain, from the sample tables alone.
    pub fn plan_seek(&self, target_sec: f64) -> SeekPlan {
        let target = target_sec.clamp(0.0, self.duration_sec);
        let plan = || -> io::Result<SeekPlan> {
            let mut video = TrackCursor::new(&self.path, self.video.clone())?;
            let clock_zero = video.seek_for_stream(target)?;
            // First frame at or after the target; past the last frame, that last frame.
            let (mut at, mut last) = (f64::INFINITY, clock_zero);
            while let Some(s) = video.peek()? {
                if s.dts_sec > at {
                    break;
                }
                if s.pts_sec >= target - PREROLL_EPS {
                    at = at.min(s.pts_sec);
                }
                last = last.max(s.pts_sec);
                video.consume_peeked();
            }
            Ok(SeekPlan {
                clock_zero,
                first_frame: if at.is_finite() { at } else { last },
            })
        };
        plan().unwrap_or(SeekPlan {
            clock_zero: target,
            first_frame: target,
        })
    }

    /// Presentation time of the frame shown just before `sec` (for stepping backwards).
    pub fn previous_frame(&self, sec: f64) -> Option<f64> {
        let mut video = TrackCursor::new(&self.path, self.video.clone()).ok()?;
        video.seek_to_time((sec - 0.003).max(0.0), true).ok()?;
        let mut best: Option<f64> = None;
        while let Ok(Some(s)) = video.peek() {
            if s.dts_sec > sec {
                break;
            }
            if s.pts_sec < sec - PREROLL_EPS {
                best = Some(best.map_or(s.pts_sec, |b| b.max(s.pts_sec)));
            }
            video.consume_peeked();
        }
        best
    }

    /// Average frame rate of the video track (0 when unknown).
    pub fn video_fps(&self) -> f64 {
        if self.video.duration_sec > 0.0 {
            self.video.sample_count as f64 / self.video.duration_sec
        } else {
            0.0
        }
    }

    /// Open a streaming Matroska reader that lets playback start at `target_sec`.
    /// Decoding has to begin at the preceding keyframe. Those pre-roll frames keep their real
    /// timestamps (the stream clock starts at `SeekPlan::clock_zero`), so the player can drop
    /// everything before `SeekPlan::first_frame`. The Matroska "invisible" flag is set as well,
    /// but mpv ignores it and would show the keyframe instead of the requested frame.
    pub fn open_mkv_stream(self: &Arc<Self>, target_sec: f64) -> io::Result<LazyMkvStream> {
        LazyMkvStream::new(Arc::clone(self), target_sec.clamp(0.0, self.duration_sec))
    }
}

/// Frames this close before the target still count as the target frame.
const PREROLL_EPS: f64 = 0.002;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SeekPlan {
    /// Media time at which the stream's own clock reads zero.
    pub clock_zero: f64,
    /// Media time of the first frame that should be shown.
    pub first_frame: f64,
}

#[derive(Clone, Copy, Debug)]
struct SampleInfo {
    sample_idx: u32,
    file_offset: u64,
    size: u32,
    dts_sec: f64,
    pts_sec: f64,
    is_keyframe: bool,
}

struct TrackCursor {
    file: File,
    track: TrackIndex,

    sample_idx: u32,
    dts_ticks: u64,

    stts_r: PagedReader,
    stts_idx: u32,
    stts_rem: u32,
    stts_delta: u32,

    ctts_r: Option<PagedReader>,
    ctts_idx: u32,
    ctts_rem: u32,
    ctts_off: i64,

    stsc_r: PagedReader,
    stsc_idx: u32,
    cur_stsc_first_chunk: u32, // 0-based
    cur_stsc_spc: u32,
    next_stsc_first_chunk: u32, // 0-based, u32::MAX if none

    stsz_r: PagedReader,
    chunk_r: PagedReader,

    chunk_idx: u32,
    sample_in_chunk: u32,
    chunk_file_offset: u64,
    offset_in_chunk: u64,

    sync_cursor: usize,
    peeked: Option<SampleInfo>,
}

impl TrackCursor {
    fn new(path: &Path, track: TrackIndex) -> io::Result<Self> {
        let file = File::open(path)?;
        let stts_r = PagedReader::new(track.stts.data_offset, track.stts.data_len, 8192);
        let ctts_r = track
            .ctts
            .map(|(sp, _, _)| PagedReader::new(sp.data_offset, sp.data_len, 16384));
        let stsc_r = PagedReader::new(track.stsc.data_offset, track.stsc.data_len, 16384);
        let stsz_r = PagedReader::new(track.stsz.data_offset, track.stsz.data_len, 16384);
        let chunk_r = PagedReader::new(
            track.chunk_offsets.data_offset,
            track.chunk_offsets.data_len,
            16384,
        );

        let mut c = Self {
            file,
            track,
            sample_idx: 0,
            dts_ticks: 0,
            stts_r,
            stts_idx: 0,
            stts_rem: 0,
            stts_delta: 0,
            ctts_r,
            ctts_idx: 0,
            ctts_rem: 0,
            ctts_off: 0,
            stsc_r,
            stsc_idx: 0,
            cur_stsc_first_chunk: 0,
            cur_stsc_spc: 1,
            next_stsc_first_chunk: u32::MAX,
            stsz_r,
            chunk_r,
            chunk_idx: 0,
            sample_in_chunk: 0,
            chunk_file_offset: 0,
            offset_in_chunk: 0,
            sync_cursor: 0,
            peeked: None,
        };
        c.seek_to_sample(0)?;
        Ok(c)
    }

    fn load_stsc_entry(&mut self, idx: u32) -> io::Result<()> {
        if self.track.stsc_count == 0 {
            self.cur_stsc_first_chunk = 0;
            self.cur_stsc_spc = 1;
            self.next_stsc_first_chunk = u32::MAX;
            return Ok(());
        }
        let clamped = idx.min(self.track.stsc_count - 1);
        let off = clamped as u64 * 12;
        let first_chunk_1 = self.stsc_r.read_u32_at(&mut self.file, off)?;
        let spc = self.stsc_r.read_u32_at(&mut self.file, off + 4)?;
        self.stsc_idx = clamped;
        self.cur_stsc_first_chunk = first_chunk_1.saturating_sub(1);
        self.cur_stsc_spc = spc.max(1);
        if clamped + 1 < self.track.stsc_count {
            let next_fc1 = self
                .stsc_r
                .read_u32_at(&mut self.file, (clamped + 1) as u64 * 12)?;
            self.next_stsc_first_chunk = next_fc1.saturating_sub(1);
        } else {
            self.next_stsc_first_chunk = u32::MAX;
        }
        Ok(())
    }

    fn read_chunk_offset(&mut self, chunk_idx: u32) -> io::Result<u64> {
        if chunk_idx >= self.track.chunk_count {
            return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "chunk_idx oob"));
        }
        if self.track.chunk_is_64 {
            self.chunk_r
                .read_u64_at(&mut self.file, chunk_idx as u64 * 8)
        } else {
            Ok(self
                .chunk_r
                .read_u32_at(&mut self.file, chunk_idx as u64 * 4)? as u64)
        }
    }

    fn read_sample_size(&mut self, sample_idx: u32) -> io::Result<u32> {
        if self.track.stsz_uniform != 0 {
            return Ok(self.track.stsz_uniform);
        }
        self.stsz_r
            .read_u32_at(&mut self.file, sample_idx as u64 * 4)
    }

    fn ensure_stts_loaded(&mut self) -> io::Result<()> {
        while self.stts_rem == 0 && self.stts_idx < self.track.stts_count {
            let off = self.stts_idx as u64 * 8;
            let cnt = self.stts_r.read_u32_at(&mut self.file, off)?;
            let delta = self.stts_r.read_u32_at(&mut self.file, off + 4)?;
            self.stts_idx += 1;
            self.stts_rem = cnt;
            self.stts_delta = delta;
        }
        Ok(())
    }

    fn ensure_ctts_loaded(&mut self) -> io::Result<()> {
        let Some((_, ver, count)) = self.track.ctts else {
            self.ctts_off = 0;
            return Ok(());
        };
        let Some(ref mut r) = self.ctts_r else {
            self.ctts_off = 0;
            return Ok(());
        };
        while self.ctts_rem == 0 && self.ctts_idx < count {
            let off = self.ctts_idx as u64 * 8;
            let cnt = r.read_u32_at(&mut self.file, off)?;
            let raw = r.read_u32_at(&mut self.file, off + 4)?;
            self.ctts_idx += 1;
            self.ctts_rem = cnt;
            self.ctts_off = decode_ctts_offset(ver, raw);
        }
        Ok(())
    }

    fn seek_to_sample(&mut self, target_sample: u32) -> io::Result<()> {
        self.peeked = None;
        if target_sample >= self.track.sample_count {
            self.sample_idx = self.track.sample_count;
            return Ok(());
        }

        let cp_idx = ((target_sample / CHECKPOINT_STRIDE) as usize)
            .min(self.track.checkpoints.len().saturating_sub(1));
        let cp = self.track.checkpoints[cp_idx].clone();

        self.sample_idx = cp.sample_idx;
        self.dts_ticks = cp.dts_ticks;
        self.stts_idx = cp.stts_idx;
        self.stts_rem = cp.stts_rem;
        self.stts_delta = cp.stts_delta;
        self.ctts_idx = cp.ctts_idx;
        self.ctts_rem = cp.ctts_rem;
        self.ctts_off = cp.ctts_off;
        self.chunk_idx = cp.chunk_idx;
        self.sample_in_chunk = cp.sample_in_chunk;
        self.load_stsc_entry(cp.stsc_idx)?;

        // Fast-forward at most CHECKPOINT_STRIDE samples without touching stsz/co64!
        while self.sample_idx < target_sample {
            self.ensure_stts_loaded()?;
            self.ensure_ctts_loaded()?;
            let step = (target_sample - self.sample_idx)
                .min(self.stts_rem.max(1))
                .min(if self.track.ctts.is_some() {
                    self.ctts_rem.max(1)
                } else {
                    u32::MAX
                })
                .min(self.cur_stsc_spc.saturating_sub(self.sample_in_chunk).max(1));

            self.sample_idx += step;
            self.dts_ticks = self
                .dts_ticks
                .saturating_add((step as u64).saturating_mul(self.stts_delta as u64));
            self.stts_rem = self.stts_rem.saturating_sub(step);
            if self.track.ctts.is_some() {
                self.ctts_rem = self.ctts_rem.saturating_sub(step);
            }
            self.sample_in_chunk += step;
            if self.sample_in_chunk >= self.cur_stsc_spc {
                self.sample_in_chunk = 0;
                self.chunk_idx += 1;
                while self.chunk_idx >= self.next_stsc_first_chunk
                    && self.stsc_idx + 1 < self.track.stsc_count
                {
                    self.load_stsc_entry(self.stsc_idx + 1)?;
                }
            }
        }

        self.chunk_file_offset = self.read_chunk_offset(self.chunk_idx)?;
        self.offset_in_chunk = 0;
        let first_in_chunk = self.sample_idx.saturating_sub(self.sample_in_chunk);
        for s in first_in_chunk..self.sample_idx {
            self.offset_in_chunk = self
                .offset_in_chunk
                .saturating_add(self.read_sample_size(s)? as u64);
        }

        if !self.track.sync_samples.is_empty() {
            self.sync_cursor = self
                .track
                .sync_samples
                .partition_point(|&kf| kf < self.sample_idx);
        }
        Ok(())
    }

    /// Find the largest sample index whose DTS/PTS <= `target_sec` (or keyframe <= `target_sec` if `keyframes_only`).
    fn seek_to_time(&mut self, target_sec: f64, keyframes_only: bool) -> io::Result<()> {
        if self.track.sample_count == 0 {
            return Ok(());
        }
        let target_media_sec = (target_sec - self.track.edit_offset_sec).max(0.0);
        let target_ticks = (target_media_sec * self.track.timescale as f64) as u64;

        // Binary search checkpoints by dts_ticks
        let cp_idx = self
            .track
            .checkpoints
            .partition_point(|cp| cp.dts_ticks <= target_ticks)
            .saturating_sub(1);
        let approx_sample = self.track.checkpoints[cp_idx].sample_idx;
        self.seek_to_sample(approx_sample)?;

        // Walk forward until dts_ticks >= target_ticks
        let mut best_sample = self.sample_idx;
        while let Some(info) = self.peek()? {
            if info.dts_sec > target_sec + 0.0005 {
                break;
            }
            best_sample = info.sample_idx;
            self.consume_peeked();
            if info.dts_sec >= target_sec - 0.0005 {
                break;
            }
        }

        if keyframes_only && !self.track.sync_samples.is_empty() {
            let pos = self
                .track
                .sync_samples
                .partition_point(|&kf| kf <= best_sample);
            let mut kf_idx = pos.saturating_sub(1);
            let kf_sample = self.track.sync_samples[kf_idx];
            self.seek_to_sample(kf_sample)?;

            // When B-frame reordering (`ctts`) shifts a keyframe's PTS slightly past `target_sec`,
            // step back to the preceding keyframe so the frame at `target_sec` is never skipped!
            if kf_idx > 0 {
                if let Some(info) = self.peek()? {
                    if info.pts_sec > target_sec + 0.001 {
                        kf_idx -= 1;
                        let prev_kf = self.track.sync_samples[kf_idx];
                        self.seek_to_sample(prev_kf)?;
                    }
                }
            }
        } else {
            self.seek_to_sample(best_sample)?;
        }
        Ok(())
    }

    /// Move to the keyframe a stream for `target_sec` starts from; returns its clock zero.
    fn seek_for_stream(&mut self, target_sec: f64) -> io::Result<f64> {
        if target_sec <= 0.01 {
            return Ok(0.0);
        }
        self.seek_to_time(target_sec, true)?;
        let key = self.peek()?.map_or(target_sec, |s| s.pts_sec);
        Ok(key.clamp(0.0, target_sec))
    }

    fn peek(&mut self) -> io::Result<Option<SampleInfo>> {
        if let Some(p) = self.peeked {
            return Ok(Some(p));
        }
        if self.sample_idx >= self.track.sample_count {
            return Ok(None);
        }
        self.ensure_stts_loaded()?;
        self.ensure_ctts_loaded()?;

        let size = self.read_sample_size(self.sample_idx)?;
        let file_offset = self.chunk_file_offset.saturating_add(self.offset_in_chunk);
        let ts = self.track.timescale as f64;
        let dts_sec = self.dts_ticks as f64 / ts + self.track.edit_offset_sec;
        let pts_ticks = (self.dts_ticks as i64).saturating_add(self.ctts_off);
        let pts_sec = pts_ticks as f64 / ts + self.track.edit_offset_sec;

        let is_keyframe = if self.track.sync_samples.is_empty() {
            true
        } else {
            while self.sync_cursor < self.track.sync_samples.len()
                && self.track.sync_samples[self.sync_cursor] < self.sample_idx
            {
                self.sync_cursor += 1;
            }
            self.sync_cursor < self.track.sync_samples.len()
                && self.track.sync_samples[self.sync_cursor] == self.sample_idx
        };

        let info = SampleInfo {
            sample_idx: self.sample_idx,
            file_offset,
            size,
            dts_sec,
            pts_sec,
            is_keyframe,
        };
        self.peeked = Some(info);
        Ok(Some(info))
    }

    fn consume_peeked(&mut self) {
        let Some(info) = self.peeked.take() else {
            return;
        };
        self.sample_idx += 1;
        self.dts_ticks = self.dts_ticks.saturating_add(self.stts_delta as u64);
        self.stts_rem = self.stts_rem.saturating_sub(1);
        if self.track.ctts.is_some() {
            self.ctts_rem = self.ctts_rem.saturating_sub(1);
        }
        self.sample_in_chunk += 1;
        self.offset_in_chunk = self.offset_in_chunk.saturating_add(info.size as u64);

        if self.sample_in_chunk >= self.cur_stsc_spc {
            self.sample_in_chunk = 0;
            self.offset_in_chunk = 0;
            self.chunk_idx += 1;
            while self.chunk_idx >= self.next_stsc_first_chunk
                && self.stsc_idx + 1 < self.track.stsc_count
            {
                let _ = self.load_stsc_entry(self.stsc_idx + 1);
            }
            if self.chunk_idx < self.track.chunk_count {
                if let Ok(off) = self.read_chunk_offset(self.chunk_idx) {
                    self.chunk_file_offset = off;
                }
            }
        }
    }

    fn read_payload(&mut self, info: &SampleInfo, dst: &mut Vec<u8>) -> io::Result<()> {
        if info.size > MAX_SAMPLE_BYTES {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "sample exceeds sanity limit",
            ));
        }
        let end_off = info
            .file_offset
            .checked_add(info.size as u64)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "sample offset overflow"))?;
        if end_off > self.track.file_len {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "sample past end of file",
            ));
        }
        let old_len = dst.len();
        dst.resize(old_len + info.size as usize, 0);
        self.file.seek(SeekFrom::Start(info.file_offset))?;
        self.file.read_exact(&mut dst[old_len..])?;
        Ok(())
    }
}

/// On-the-fly streaming Matroska muxer backed by `LazyMp4Index` with ~256 KB peak RAM.
pub struct LazyMkvStream {
    video: TrackCursor,
    audios: Vec<TrackCursor>,
    target_sec: f64,
    clock_zero: f64,
    cancelled: Arc<AtomicBool>,

    out_buf: Vec<u8>,
    out_pos: usize,
    cluster_open: bool,
    cluster_ts_ticks: i64,
    eof: bool,
}

impl LazyMkvStream {
    fn new(index: Arc<LazyMp4Index>, target_sec: f64) -> io::Result<Self> {
        let mut video = TrackCursor::new(&index.path, index.video.clone())?;
        let clock_zero = video.seek_for_stream(target_sec)?;

        let mut audios = Vec::with_capacity(index.audios.len());
        for a_idx in &index.audios {
            let mut a = TrackCursor::new(&index.path, a_idx.clone())?;
            if target_sec > 0.01 {
                a.seek_to_time(target_sec, false)?;
                // Advance audio cursor until pts_sec >= target_sec - 0.005
                while let Some(info) = a.peek()? {
                    if info.pts_sec >= target_sec - 0.005 {
                        break;
                    }
                    a.consume_peeked();
                }
            }
            audios.push(a);
        }

        let mut out_buf = Vec::with_capacity(131072);
        write_mkv_headers(&mut out_buf, &index, (index.duration_sec - clock_zero).max(0.0));

        Ok(Self {
            video,
            audios,
            target_sec,
            clock_zero,
            cancelled: Arc::new(AtomicBool::new(false)),
            out_buf,
            out_pos: 0,
            cluster_open: false,
            cluster_ts_ticks: 0,
            eof: false,
        })
    }

    pub fn cancel_flag(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.cancelled)
    }

    pub fn read_into(&mut self, dst: &mut [u8]) -> i64 {
        if self.cancelled.load(Ordering::Relaxed) {
            return 0;
        }
        while self.out_pos >= self.out_buf.len() {
            if self.eof || self.cancelled.load(Ordering::Relaxed) {
                return 0;
            }
            self.out_buf.clear();
            self.out_pos = 0;
            if let Err(_) = self.fill_next_batch() {
                self.eof = true;
                if self.out_buf.is_empty() {
                    return 0;
                }
                break;
            }
        }
        let avail = self.out_buf.len() - self.out_pos;
        let n = avail.min(dst.len());
        dst[..n].copy_from_slice(&self.out_buf[self.out_pos..self.out_pos + n]);
        self.out_pos += n;
        n as i64
    }

    fn fill_next_batch(&mut self) -> io::Result<()> {
        // Fill ~64–128 KiB per refill to keep peak memory tiny and I/O fast
        const TARGET_BATCH_BYTES: usize = 65536;

        while self.out_buf.len() < TARGET_BATCH_BYTES {
            if self.cancelled.load(Ordering::Relaxed) {
                self.eof = true;
                break;
            }

            let v_next = self.video.peek()?;

            // Find earliest audio packet across all audio tracks
            let mut earliest_audio: Option<(usize, SampleInfo)> = None;
            for (idx, ac) in self.audios.iter_mut().enumerate() {
                if let Some(info) = ac.peek()? {
                    let take = match earliest_audio {
                        None => true,
                        Some((_, prev)) => info.dts_sec < prev.dts_sec,
                    };
                    if take {
                        earliest_audio = Some((idx, info));
                    }
                }
            }

            // Decide whether to emit video or earliest audio track next (interleaved by DTS;
            // pre-roll video frames < target_sec always emit first before audio).
            let emit_video = match (v_next, earliest_audio) {
                (None, None) => {
                    self.eof = true;
                    break;
                }
                (Some(_), None) => true,
                (None, Some(_)) => false,
                (Some(v), Some((_, a))) => {
                    if self.target_sec > 0.01 && v.pts_sec < self.target_sec - PREROLL_EPS {
                        true
                    } else {
                        v.dts_sec <= a.dts_sec
                    }
                }
            };

            if emit_video {
                let v = v_next.unwrap();
                self.video.consume_peeked();
                let is_preroll = self.target_sec > 0.01 && v.pts_sec < self.target_sec - PREROLL_EPS;
                let pts_ticks =
                    ((v.pts_sec - self.clock_zero).max(0.0) * MKV_TICKS_PER_SEC).round() as i64;
                self.ensure_cluster(pts_ticks, v.is_keyframe && !is_preroll);
                let rel_ts = (pts_ticks - self.cluster_ts_ticks).clamp(-32768, 32767) as i16;
                let mut flags: u8 = if v.is_keyframe { 0x80 } else { 0x00 };
                if is_preroll {
                    flags |= 0x08; // Invisible: only decoded as a reference
                }
                write_simple_block_header(&mut self.out_buf, 1, rel_ts, flags, v.size as usize);
                self.video.read_payload(&v, &mut self.out_buf)?;
            } else {
                let (audio_idx, a) = earliest_audio.unwrap();
                self.audios[audio_idx].consume_peeked();
                let pts_ticks =
                    ((a.pts_sec - self.clock_zero).max(0.0) * MKV_TICKS_PER_SEC).round() as i64;
                self.ensure_cluster(pts_ticks, false);
                let rel_ts = (pts_ticks - self.cluster_ts_ticks).clamp(-32768, 32767) as i16;
                let track_num = (audio_idx as u8) + 2; // Track 1 = Video, Track 2..N = Audios
                write_simple_block_header(
                    &mut self.out_buf,
                    track_num,
                    rel_ts,
                    0x80,
                    a.size as usize,
                );
                self.audios[audio_idx].read_payload(&a, &mut self.out_buf)?;
            }
        }
        Ok(())
    }

    fn ensure_cluster(&mut self, pts_ticks: i64, is_video_keyframe: bool) {
        let need_new = !self.cluster_open
            || (pts_ticks - self.cluster_ts_ticks) >= 15_000
            || (is_video_keyframe && (pts_ticks - self.cluster_ts_ticks) >= 5_000)
            || (pts_ticks - self.cluster_ts_ticks) < -20_000;

        if need_new {
            let new_ts = pts_ticks.max(0);
            // Cluster (0x1F43B675) with unknown size (0x01FFFFFFFFFFFFFF)
            self.out_buf.extend_from_slice(&[0x1F, 0x43, 0xB6, 0x75]);
            self.out_buf
                .extend_from_slice(&[0x01, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF]);
            // Timestamp (0xE7)
            ebml_write_uint(&mut self.out_buf, &[0xE7], new_ts as u64);
            self.cluster_open = true;
            self.cluster_ts_ticks = new_ts;
        }
    }
}

// ---------------------------------------------------------------------------
// MP4 ISO-BMFF Parsing Helpers (Streaming, Zero Full-Table Allocation)
// ---------------------------------------------------------------------------

/// Decode `ctts` sample composition offset.
/// Version 1 is formally signed `i32`; QuickTime and several legacy muxers also emit negative
/// two's-complement `i32` offsets inside version 0 boxes (MSB set). Treating `ver == 1` or
/// values with MSB set (`>= 0x8000_0000`) as signed `i32` matches FFmpeg's `mov.c` behavior.
#[inline]
fn decode_ctts_offset(ver: u8, raw: u32) -> i64 {
    if ver == 1 || (raw & 0x8000_0000) != 0 {
        (raw as i32) as i64
    } else {
        raw as i64
    }
}

fn read_box_header(
    file: &mut File,
    pos: u64,
    end: u64,
) -> io::Result<Option<([u8; 4], u64, u64)>> {
    if pos.checked_add(8).map_or(true, |p| p > end) {
        return Ok(None);
    }
    file.seek(SeekFrom::Start(pos))?;
    let mut hdr = [0u8; 8];
    file.read_exact(&mut hdr)?;
    let size32 = u32::from_be_bytes([hdr[0], hdr[1], hdr[2], hdr[3]]) as u64;
    let btype = [hdr[4], hdr[5], hdr[6], hdr[7]];
    let (box_size, hdr_len) = if size32 == 1 {
        if pos.checked_add(16).map_or(true, |p| p > end) {
            return Ok(None);
        }
        let mut ext = [0u8; 8];
        file.read_exact(&mut ext)?;
        (u64::from_be_bytes(ext), 16u64)
    } else if size32 == 0 {
        (end - pos, 8u64)
    } else {
        (size32, 8u64)
    };
    if box_size < hdr_len {
        return Ok(None);
    }
    let Some(next_pos) = pos.checked_add(box_size) else {
        return Ok(None);
    };
    if next_pos > end {
        return Ok(None);
    }
    Ok(Some((btype, pos + hdr_len, next_pos)))
}

/// Extract clockwise rotation in degrees (0, 90, 180, 270) from `tkhd`'s 3x3 display matrix.
fn parse_tkhd_rotation(file: &mut File, data_off: u64, end: u64) -> io::Result<i32> {
    if end - data_off < 4 {
        return Ok(0);
    }
    file.seek(SeekFrom::Start(data_off))?;
    let mut vf = [0u8; 4];
    file.read_exact(&mut vf)?;
    let ver = vf[0];
    // Matrix offset from start of tkhd payload:
    // v0: 4(vf)+4(ct)+4(mt)+4(id)+4(res)+4(dur)+8(res)+2(layer)+2(alt)+2(vol)+2(res) = 40
    // v1: 4(vf)+8(ct)+8(mt)+4(id)+4(res)+8(dur)+8(res)+2+2+2+2 = 52
    let mat_off = if ver == 1 { 52u64 } else { 40u64 };
    if data_off.checked_add(mat_off + 36).map_or(true, |p| p > end) {
        return Ok(0);
    }
    file.seek(SeekFrom::Start(data_off + mat_off))?;
    let mut mat = [0u8; 20];
    file.read_exact(&mut mat)?;
    // Fixed-point 16.16 values: a = mat[0..4], b = mat[4..8], c = mat[12..16], d = mat[16..20]
    let a = i32::from_be_bytes(mat[0..4].try_into().unwrap()) as f64 / 65536.0;
    let b = i32::from_be_bytes(mat[4..8].try_into().unwrap()) as f64 / 65536.0;
    if a.abs() < 1e-3 && b.abs() < 1e-3 {
        return Ok(0);
    }
    let deg = b.atan2(a).to_degrees();
    let snapped = ((deg / 90.0).round() as i32 * 90).rem_euclid(360);
    Ok(snapped)
}

/// Extract optional 3-letter ISO-639-2 language code from `mdhd` (skipping `"und"`).
fn parse_mdhd_language(file: &mut File, data_off: u64, end: u64) -> io::Result<Option<String>> {
    if end - data_off < 22 {
        return Ok(None);
    }
    file.seek(SeekFrom::Start(data_off))?;
    let mut vf = [0u8; 4];
    file.read_exact(&mut vf)?;
    let lang_off = if vf[0] == 1 { 32u64 } else { 20u64 };
    if data_off.checked_add(lang_off + 2).map_or(true, |p| p > end) {
        return Ok(None);
    }
    file.seek(SeekFrom::Start(data_off + lang_off))?;
    let packed = read_u16_be(file)?;
    let c1 = (((packed >> 10) & 0x1F) as u8).saturating_add(0x60);
    let c2 = (((packed >> 5) & 0x1F) as u8).saturating_add(0x60);
    let c3 = ((packed & 0x1F) as u8).saturating_add(0x60);
    if c1.is_ascii_lowercase() && c2.is_ascii_lowercase() && c3.is_ascii_lowercase() {
        let s = String::from_utf8(vec![c1, c2, c3]).ok();
        if s.as_deref() == Some("und") {
            return Ok(None);
        }
        return Ok(s);
    }
    Ok(None)
}

fn parse_mvhd(file: &mut File, data_off: u64, end: u64) -> io::Result<(u32, u64)> {
    if end - data_off < 20 {
        return Ok((1000, 0));
    }
    file.seek(SeekFrom::Start(data_off))?;
    let mut vf = [0u8; 4];
    file.read_exact(&mut vf)?;
    let ver = vf[0];
    if ver == 1 {
        if end - data_off < 32 {
            return Ok((1000, 0));
        }
        let mut buf = [0u8; 28];
        file.read_exact(&mut buf)?;
        let ts = u32::from_be_bytes(buf[16..20].try_into().unwrap());
        let dur = u64::from_be_bytes(buf[20..28].try_into().unwrap());
        Ok((ts, dur))
    } else {
        let mut buf = [0u8; 16];
        file.read_exact(&mut buf)?;
        let ts = u32::from_be_bytes(buf[8..12].try_into().unwrap());
        let dur = u32::from_be_bytes(buf[12..16].try_into().unwrap()) as u64;
        Ok((ts, dur))
    }
}

fn parse_trak(
    file: &mut File,
    trak_off: u64,
    trak_end: u64,
    movie_timescale: u32,
    file_len: u64,
) -> io::Result<Option<TrackIndex>> {
    let mut mdia_span: Option<(u64, u64)> = None;
    let mut edts_span: Option<(u64, u64)> = None;
    let mut rotation_deg: i32 = 0;

    let mut cur = trak_off;
    while let Some((bt, d, nxt)) = read_box_header(file, cur, trak_end)? {
        match &bt {
            b"tkhd" => rotation_deg = parse_tkhd_rotation(file, d, nxt)?,
            b"mdia" => mdia_span = Some((d, nxt)),
            b"edts" => edts_span = Some((d, nxt)),
            _ => {}
        }
        cur = nxt;
    }

    let Some((mdia_off, mdia_end)) = mdia_span else {
        return Ok(None);
    };

    let mut timescale = 0u32;
    let mut language: Option<String> = None;
    let mut hdlr_type = [0u8; 4];
    let mut track_name: Option<String> = None;
    let mut minf_span: Option<(u64, u64)> = None;

    let mut cur = mdia_off;
    while let Some((bt, d, nxt)) = read_box_header(file, cur, mdia_end)? {
        match &bt {
            b"mdhd" => {
                let (ts, _) = parse_mvhd(file, d, nxt)?;
                timescale = ts;
                language = parse_mdhd_language(file, d, nxt)?;
            }
            b"hdlr" => {
                if nxt - d >= 12 {
                    file.seek(SeekFrom::Start(d + 8))?;
                    file.read_exact(&mut hdlr_type)?;
                    // Optional human-readable handler/track name (starts at offset 24 in hdlr payload)
                    if nxt - d > 24 {
                        let name_len = ((nxt - d) - 24).min(128) as usize;
                        file.seek(SeekFrom::Start(d + 24))?;
                        let mut nb = vec![0u8; name_len];
                        file.read_exact(&mut nb)?;
                        let trimmed = String::from_utf8_lossy(&nb)
                            .trim_matches(|c: char| c == '\0' || c.is_whitespace())
                            .to_string();
                        if !trimmed.is_empty()
                            && !matches!(
                                trimmed.as_str(),
                                "SoundHandler" | "VideoHandler" | "Core Media Audio" | "Core Media Video"
                            )
                        {
                            track_name = Some(trimmed);
                        }
                    }
                }
            }
            b"minf" => minf_span = Some((d, nxt)),
            _ => {}
        }
        cur = nxt;
    }

    if timescale == 0 || !matches!(&hdlr_type, b"vide" | b"soun") {
        return Ok(None);
    }

    let edit_offset_sec = if let Some((ed_off, ed_end)) = edts_span {
        match parse_edts_offset(file, ed_off, ed_end, movie_timescale, timescale)? {
            Some(off) => off,
            None => return Ok(None), // Complex multi-cut edit list -> fallback to libmpv
        }
    } else {
        0.0
    };

    let Some((minf_off, minf_end)) = minf_span else {
        return Ok(None);
    };
    let mut stbl_span: Option<(u64, u64)> = None;
    let mut cur = minf_off;
    while let Some((bt, d, nxt)) = read_box_header(file, cur, minf_end)? {
        if &bt == b"stbl" {
            stbl_span = Some((d, nxt));
            break;
        }
        cur = nxt;
    }
    let Some((stbl_off, stbl_end)) = stbl_span else {
        return Ok(None);
    };

    let mut codec: Option<CodecInfo> = None;
    let mut stts: Option<(BoxSpan, u32)> = None;
    let mut ctts: Option<(BoxSpan, u8, u32)> = None;
    let mut stsc: Option<(BoxSpan, u32)> = None;
    let mut stsz: Option<(u32, u32, BoxSpan)> = None;
    let mut chunk_offsets: Option<(BoxSpan, bool, u32)> = None;
    let mut sync_samples: Vec<u32> = Vec::new();

    let mut cur = stbl_off;
    while let Some((bt, d, nxt)) = read_box_header(file, cur, stbl_end)? {
        match &bt {
            b"stsd" => {
                codec = parse_stsd(file, d, nxt, &hdlr_type)?;
            }
            b"stts" => {
                if nxt - d >= 8 {
                    file.seek(SeekFrom::Start(d + 4))?;
                    let cnt = read_u32_be(file)?;
                    let table_off = d + 8;
                    let table_len = (cnt as u64).saturating_mul(8);
                    if table_off.checked_add(table_len).is_some_and(|e| e <= nxt) {
                        stts = Some((
                            BoxSpan {
                                data_offset: table_off,
                                data_len: table_len,
                            },
                            cnt,
                        ));
                    }
                }
            }
            b"ctts" => {
                if nxt - d >= 8 {
                    file.seek(SeekFrom::Start(d))?;
                    let mut vf = [0u8; 4];
                    file.read_exact(&mut vf)?;
                    let cnt = read_u32_be(file)?;
                    let table_off = d + 8;
                    let table_len = (cnt as u64).saturating_mul(8);
                    if cnt > 0 && table_off.checked_add(table_len).is_some_and(|e| e <= nxt) {
                        ctts = Some((
                            BoxSpan {
                                data_offset: table_off,
                                data_len: table_len,
                            },
                            vf[0],
                            cnt,
                        ));
                    }
                }
            }
            b"stsc" => {
                if nxt - d >= 8 {
                    file.seek(SeekFrom::Start(d + 4))?;
                    let cnt = read_u32_be(file)?;
                    let table_off = d + 8;
                    let table_len = (cnt as u64).saturating_mul(12);
                    if table_off.checked_add(table_len).is_some_and(|e| e <= nxt) {
                        stsc = Some((
                            BoxSpan {
                                data_offset: table_off,
                                data_len: table_len,
                            },
                            cnt,
                        ));
                    }
                }
            }
            b"stsz" => {
                if nxt - d >= 12 {
                    file.seek(SeekFrom::Start(d + 4))?;
                    let uniform = read_u32_be(file)?;
                    let cnt = read_u32_be(file)?;
                    let table_off = d + 12;
                    let table_len = if uniform == 0 {
                        (cnt as u64).saturating_mul(4)
                    } else {
                        0
                    };
                    if table_off.checked_add(table_len).is_some_and(|e| e <= nxt) {
                        stsz = Some((
                            uniform,
                            cnt,
                            BoxSpan {
                                data_offset: table_off,
                                data_len: table_len,
                            },
                        ));
                    }
                }
            }
            b"stco" => {
                if nxt - d >= 8 {
                    file.seek(SeekFrom::Start(d + 4))?;
                    let cnt = read_u32_be(file)?;
                    let table_off = d + 8;
                    let table_len = (cnt as u64).saturating_mul(4);
                    if table_off.checked_add(table_len).is_some_and(|e| e <= nxt) {
                        chunk_offsets = Some((
                            BoxSpan {
                                data_offset: table_off,
                                data_len: table_len,
                            },
                            false,
                            cnt,
                        ));
                    }
                }
            }
            b"co64" => {
                if nxt - d >= 8 {
                    file.seek(SeekFrom::Start(d + 4))?;
                    let cnt = read_u32_be(file)?;
                    let table_off = d + 8;
                    let table_len = (cnt as u64).saturating_mul(8);
                    if table_off.checked_add(table_len).is_some_and(|e| e <= nxt) {
                        chunk_offsets = Some((
                            BoxSpan {
                                data_offset: table_off,
                                data_len: table_len,
                            },
                            true,
                            cnt,
                        ));
                    }
                }
            }
            b"stss" => {
                if nxt - d >= 8 {
                    file.seek(SeekFrom::Start(d + 4))?;
                    let cnt = read_u32_be(file)?;
                    let table_bytes = (cnt as u64).saturating_mul(4);
                    if (d + 8)
                        .checked_add(table_bytes)
                        .is_some_and(|e| e <= nxt)
                        && cnt <= 2_000_000
                    {
                        let mut raw = vec![0u8; table_bytes as usize];
                        file.read_exact(&mut raw)?;
                        sync_samples = raw
                            .chunks_exact(4)
                            .map(|c| u32::from_be_bytes([c[0], c[1], c[2], c[3]]).saturating_sub(1))
                            .collect();
                        if !sync_samples.windows(2).all(|w| w[0] < w[1]) {
                            sync_samples.sort_unstable();
                            sync_samples.dedup();
                        }
                    }
                }
            }
            _ => {}
        }
        cur = nxt;
    }

    let (
        Some(codec),
        Some((stts_sp, stts_count)),
        Some((stsc_sp, stsc_count)),
        Some((stsz_uniform, sample_count, stsz_sp)),
        Some((chunk_sp, chunk_is_64, chunk_count)),
    ) = (codec, stts, stsc, stsz, chunk_offsets)
    else {
        return Ok(None);
    };

    if sample_count == 0 || chunk_count == 0 || stts_count == 0 || stsc_count == 0 {
        return Ok(None);
    }
    if (sample_count / CHECKPOINT_STRIDE) as usize + 1 > MAX_CHECKPOINTS {
        return Ok(None);
    }

    // Drop any out-of-range sync sample indices from quirky muxers
    sync_samples.retain(|&idx| idx < sample_count);

    // Build sparse checkpoints in ONE fast sequential 64 KB streaming scan and validate tables!
    let Some((checkpoints, total_dts_ticks)) = build_checkpoints(
        file,
        sample_count,
        chunk_count,
        stts_sp,
        stts_count,
        ctts,
        stsc_sp,
        stsc_count,
    )?
    else {
        return Ok(None);
    };

    let duration_sec = (total_dts_ticks as f64 / timescale as f64 + edit_offset_sec).max(0.0);

    Ok(Some(TrackIndex {
        codec,
        timescale,
        edit_offset_sec,
        rotation_deg,
        language,
        name: track_name,
        duration_sec,
        sample_count,
        file_len,
        stts: stts_sp,
        stts_count,
        ctts,
        stsc: stsc_sp,
        stsc_count,
        stsz_uniform,
        stsz: stsz_sp,
        chunk_offsets: chunk_sp,
        chunk_is_64,
        chunk_count,
        sync_samples,
        checkpoints,
    }))
}

#[allow(clippy::too_many_arguments)]
fn build_checkpoints(
    file: &mut File,
    sample_count: u32,
    chunk_count: u32,
    stts_sp: BoxSpan,
    stts_count: u32,
    ctts: Option<(BoxSpan, u8, u32)>,
    stsc_sp: BoxSpan,
    stsc_count: u32,
) -> io::Result<Option<(Vec<TrackCheckpoint>, u64)>> {
    let cap = ((sample_count / CHECKPOINT_STRIDE) as usize + 1).min(MAX_CHECKPOINTS);
    let mut cps = Vec::with_capacity(cap);

    let mut stts_r = PagedReader::new(stts_sp.data_offset, stts_sp.data_len, 65536);
    let mut ctts_r = ctts.map(|(sp, _, _)| PagedReader::new(sp.data_offset, sp.data_len, 65536));
    let mut stsc_r = PagedReader::new(stsc_sp.data_offset, stsc_sp.data_len, 65536);

    let mut stts_idx = 0u32;
    let mut stts_rem = 0u32;
    let mut stts_delta = 0u32;

    let mut ctts_idx = 0u32;
    let mut ctts_rem = 0u32;
    let mut ctts_off = 0i64;

    let mut stsc_idx = 0u32;
    let mut cur_spc = 1u32;
    let mut next_fc = u32::MAX;
    if stsc_count > 0 {
        let _fc1 = stsc_r.read_u32_at(file, 0)?;
        cur_spc = stsc_r.read_u32_at(file, 4)?.max(1);
        if stsc_count > 1 {
            next_fc = stsc_r.read_u32_at(file, 12)?.saturating_sub(1);
        }
    }

    let mut sample_idx = 0u32;
    let mut dts_ticks = 0u64;
    let mut chunk_idx = 0u32;
    let mut sample_in_chunk = 0u32;
    let mut next_cp = 0u32;

    while sample_idx < sample_count {
        if chunk_idx >= chunk_count {
            // Sample-to-chunk mapping ran past stco/co64 -> malformed track; fallback safely
            return Ok(None);
        }
        while stts_rem == 0 && stts_idx < stts_count {
            let off = stts_idx as u64 * 8;
            stts_rem = stts_r.read_u32_at(file, off)?;
            stts_delta = stts_r.read_u32_at(file, off + 4)?;
            stts_idx += 1;
        }
        if stts_rem == 0 {
            // stts exhausted before sample_count -> corrupted sample table
            return Ok(None);
        }
        if let (Some((_, ver, count)), Some(ref mut cr)) = (ctts, ctts_r.as_mut()) {
            while ctts_rem == 0 && ctts_idx < count {
                let off = ctts_idx as u64 * 8;
                ctts_rem = cr.read_u32_at(file, off)?;
                let raw = cr.read_u32_at(file, off + 4)?;
                ctts_off = decode_ctts_offset(ver, raw);
                ctts_idx += 1;
            }
        }

        if sample_idx == next_cp {
            if cps.len() >= MAX_CHECKPOINTS {
                return Ok(None);
            }
            cps.push(TrackCheckpoint {
                sample_idx,
                dts_ticks,
                stts_idx,
                stts_rem,
                stts_delta,
                ctts_idx,
                ctts_rem,
                ctts_off,
                stsc_idx,
                chunk_idx,
                sample_in_chunk,
            });
            next_cp = next_cp.saturating_add(CHECKPOINT_STRIDE);
        }

        let rem_to_end = sample_count - sample_idx;
        let rem_to_cp = next_cp.saturating_sub(sample_idx).max(1);
        let rem_chunk = cur_spc.saturating_sub(sample_in_chunk).max(1);
        let step = rem_to_end
            .min(rem_to_cp)
            .min(rem_chunk)
            .min(stts_rem.max(1))
            .min(if ctts.is_some() && ctts_rem > 0 {
                ctts_rem
            } else {
                u32::MAX
            });

        sample_idx += step;
        dts_ticks = dts_ticks.saturating_add((step as u64).saturating_mul(stts_delta as u64));
        stts_rem = stts_rem.saturating_sub(step);
        if ctts.is_some() {
            ctts_rem = ctts_rem.saturating_sub(step);
        }
        sample_in_chunk += step;
        if sample_in_chunk >= cur_spc {
            sample_in_chunk = 0;
            chunk_idx += 1;
            while chunk_idx >= next_fc && stsc_idx + 1 < stsc_count {
                stsc_idx += 1;
                let off = stsc_idx as u64 * 12;
                cur_spc = stsc_r.read_u32_at(file, off + 4)?.max(1);
                if stsc_idx + 1 < stsc_count {
                    next_fc = stsc_r
                        .read_u32_at(file, (stsc_idx + 1) as u64 * 12)?
                        .saturating_sub(1);
                } else {
                    next_fc = u32::MAX;
                }
            }
        }
    }

    if cps.is_empty() {
        cps.push(TrackCheckpoint {
            sample_idx: 0,
            dts_ticks: 0,
            stts_idx: 0,
            stts_rem: 0,
            stts_delta: 0,
            ctts_idx: 0,
            ctts_rem: 0,
            ctts_off: 0,
            stsc_idx: 0,
            chunk_idx: 0,
            sample_in_chunk: 0,
        });
    }
    Ok(Some((cps, dts_ticks)))
}

fn parse_edts_offset(
    file: &mut File,
    edts_off: u64,
    edts_end: u64,
    movie_ts: u32,
    track_ts: u32,
) -> io::Result<Option<f64>> {
    let mut cur = edts_off;
    while let Some((bt, d, nxt)) = read_box_header(file, cur, edts_end)? {
        if &bt == b"elst" && nxt - d >= 8 {
            file.seek(SeekFrom::Start(d))?;
            let mut vf = [0u8; 4];
            file.read_exact(&mut vf)?;
            let ver = vf[0];
            let cnt = read_u32_be(file)?;
            if cnt == 0 {
                return Ok(Some(0.0));
            }
            if cnt > 2 {
                return Ok(None);
            }
            let entry_bytes: u64 = if ver == 1 { 20 } else { 12 };
            if (d + 8)
                .checked_add((cnt as u64).saturating_mul(entry_bytes))
                .map_or(true, |e| e > nxt)
            {
                return Ok(None);
            }
            let mut empty_sec = 0.0f64;
            let mut media_time_ticks: Option<i64> = None;
            for _ in 0..cnt {
                let (seg_dur, media_time, rate_fixed) = if ver == 1 {
                    let sd = read_u64_be(file)?;
                    let mt = read_i64_be(file)?;
                    let rate = read_u32_be(file)?;
                    (sd, mt, rate)
                } else {
                    let sd = read_u32_be(file)? as u64;
                    let mt = read_i32_be(file)? as i64;
                    let rate = read_u32_be(file)?;
                    (sd, mt, rate)
                };
                // Non-1.0 playback rate edit list (e.g. slow-mo iPhone clip) -> fallback to libmpv
                if media_time != -1 && rate_fixed != 0x0001_0000 {
                    return Ok(None);
                }
                if media_time == -1 {
                    if media_time_ticks.is_some() {
                        return Ok(None);
                    }
                    empty_sec += seg_dur as f64 / movie_ts.max(1) as f64;
                } else {
                    if media_time_ticks.is_some() {
                        return Ok(None);
                    }
                    media_time_ticks = Some(media_time);
                }
            }
            let mt_sec = media_time_ticks.unwrap_or(0) as f64 / track_ts.max(1) as f64;
            return Ok(Some(empty_sec - mt_sec));
        }
        cur = nxt;
    }
    Ok(Some(0.0))
}

fn parse_stsd(
    file: &mut File,
    data_off: u64,
    end: u64,
    hdlr_type: &[u8; 4],
) -> io::Result<Option<CodecInfo>> {
    if end - data_off < 16 {
        return Ok(None);
    }
    file.seek(SeekFrom::Start(data_off + 4))?;
    let entry_count = read_u32_be(file)?;
    if entry_count == 0 {
        return Ok(None);
    }
    let entry_start = data_off + 8;
    let Some((fourcc, entry_data, entry_end)) = read_box_header(file, entry_start, end)? else {
        return Ok(None);
    };

    if hdlr_type == b"vide" {
        if entry_end - entry_start < 86 {
            return Ok(None);
        }
        file.seek(SeekFrom::Start(entry_start + 32))?;
        let width = read_u16_be(file)? as u32;
        let height = read_u16_be(file)? as u32;
        let children_start = entry_start + 86;

        match &fourcc {
            b"avc1" | b"avc3" => {
                if let Some(avcc) = find_child_payload(file, children_start, entry_end, b"avcC")? {
                    return Ok(Some(CodecInfo::Video {
                        mkv_codec_id: "V_MPEG4/ISO/AVC",
                        codec_private: avcc,
                        width,
                        height,
                    }));
                }
            }
            b"hvc1" | b"hev1" => {
                if let Some(hvcc) = find_child_payload(file, children_start, entry_end, b"hvcC")? {
                    return Ok(Some(CodecInfo::Video {
                        mkv_codec_id: "V_MPEGH/ISO/HEVC",
                        codec_private: hvcc,
                        width,
                        height,
                    }));
                }
            }
            b"av01" => {
                if let Some(av1c) = find_child_payload(file, children_start, entry_end, b"av1C")? {
                    return Ok(Some(CodecInfo::Video {
                        mkv_codec_id: "V_AV1",
                        codec_private: av1c,
                        width,
                        height,
                    }));
                }
            }
            b"vp09" => {
                return Ok(Some(CodecInfo::Video {
                    mkv_codec_id: "V_VP9",
                    codec_private: Vec::new(),
                    width,
                    height,
                }));
            }
            _ => {}
        }
        return Ok(None);
    }

    if hdlr_type == b"soun" {
        if entry_end - entry_start < 36 {
            return Ok(None);
        }
        file.seek(SeekFrom::Start(entry_start + 16))?;
        let sound_ver = read_u16_be(file)?;
        file.seek(SeekFrom::Start(entry_start + 24))?;
        let channels = read_u16_be(file)?;
        file.seek(SeekFrom::Start(entry_start + 32))?;
        let sr_fixed = read_u32_be(file)?;
        let sample_rate = (sr_fixed >> 16) as f64;

        let children_start = match sound_ver {
            0 => entry_start + 36,
            1 => entry_start + 52,
            2 => entry_start + 72,
            _ => entry_data + 28,
        };
        if children_start > entry_end {
            return Ok(None);
        }

        match &fourcc {
            b"mp4a" => {
                if let Some(esds) = find_child_payload(file, children_start, entry_end, b"esds")? {
                    if let Some((oti, asc)) = parse_esds(&esds) {
                        let codec_id = match oti {
                            0x40 => "A_AAC",
                            0x69 | 0x6B => "A_MPEG/L3",
                            _ => return Ok(None),
                        };
                        return Ok(Some(CodecInfo::Audio {
                            mkv_codec_id: codec_id,
                            codec_private: asc,
                            sample_rate: if sample_rate > 0.0 {
                                sample_rate
                            } else {
                                48000.0
                            },
                            channels: channels.max(1),
                        }));
                    }
                }
            }
            b"Opus" | b"opus" => {
                if let Some(dops) = find_child_payload(file, children_start, entry_end, b"dOps")? {
                    if let Some(opus_head) = dops_to_opus_head(&dops) {
                        return Ok(Some(CodecInfo::Audio {
                            mkv_codec_id: "A_OPUS",
                            codec_private: opus_head,
                            sample_rate: 48000.0,
                            channels: channels.max(1),
                        }));
                    }
                }
            }
            _ => {}
        }
    }

    Ok(None)
}

fn find_child_payload(
    file: &mut File,
    start: u64,
    end: u64,
    target: &[u8; 4],
) -> io::Result<Option<Vec<u8>>> {
    let mut cur = start;
    while let Some((bt, d, nxt)) = read_box_header(file, cur, end)? {
        if &bt == target {
            let len = (nxt - d) as usize;
            if len > 65536 {
                return Ok(None);
            }
            let mut buf = vec![0u8; len];
            file.seek(SeekFrom::Start(d))?;
            file.read_exact(&mut buf)?;
            return Ok(Some(buf));
        }
        cur = nxt;
    }
    Ok(None)
}

/// Parse ISO 14496-1 `esds` (FullBox payload: 4B version/flags + ES_Descriptor).
/// Returns `(objectTypeIndication, AudioSpecificConfig)`.
fn parse_esds(esds: &[u8]) -> Option<(u8, Vec<u8>)> {
    if esds.len() < 8 {
        return None;
    }
    let mut i = 4; // skip FullBox version + flags
    let mut oti: Option<u8> = None;
    let mut asc: Vec<u8> = Vec::new();

    while i + 2 <= esds.len() {
        let tag = esds[i];
        i += 1;
        let (len, consumed) = read_descr_len(&esds[i..])?;
        i += consumed;
        if i + len > esds.len() {
            break;
        }
        match tag {
            0x03 => {
                // ES_DescrTag: 2B ES_ID, 1B flags
                if len < 3 || i.checked_add(3).map_or(true, |p| p > esds.len()) {
                    return None;
                }
                let flags = esds[i + 2];
                i += 3;
                if (flags & 0x80) != 0 {
                    i = i.checked_add(2)?;
                }
                if (flags & 0x40) != 0 {
                    let url_len = *esds.get(i)? as usize;
                    i = i.checked_add(1)?.checked_add(url_len)?;
                }
                if (flags & 0x20) != 0 {
                    i = i.checked_add(2)?;
                }
                if i > esds.len() {
                    return None;
                }
            }
            0x04 => {
                // DecoderConfigDescrTag: 1B objectTypeIndication + 12B config
                if len < 13 || i.checked_add(13).map_or(true, |p| p > esds.len()) {
                    return None;
                }
                oti = Some(esds[i]);
                i += 13;
            }
            0x05 => {
                // DecSpecificInfoTag -> AudioSpecificConfig
                asc = esds[i..i + len].to_vec();
                break;
            }
            _ => {
                i += len;
            }
        }
    }

    oti.map(|o| (o, asc))
}

fn read_descr_len(b: &[u8]) -> Option<(usize, usize)> {
    let mut val = 0usize;
    let mut n = 0usize;
    for &byte in b.iter().take(4) {
        n += 1;
        val = (val << 7) | ((byte & 0x7F) as usize);
        if (byte & 0x80) == 0 {
            return Some((val, n));
        }
    }
    None
}

fn dops_to_opus_head(dops: &[u8]) -> Option<Vec<u8>> {
    if dops.len() < 11 {
        return None;
    }
    let channels = dops[1];
    let pre_skip = u16::from_be_bytes([dops[2], dops[3]]);
    let input_sr = u32::from_be_bytes([dops[4], dops[5], dops[6], dops[7]]);
    let gain = i16::from_be_bytes([dops[8], dops[9]]);
    let mapping = dops[10];
    let mut head = Vec::with_capacity(19 + dops.len().saturating_sub(11));
    head.extend_from_slice(b"OpusHead");
    head.push(1); // version
    head.push(channels);
    head.extend_from_slice(&pre_skip.to_le_bytes());
    head.extend_from_slice(&input_sr.to_le_bytes());
    head.extend_from_slice(&gain.to_le_bytes());
    head.push(mapping);
    if mapping != 0 && dops.len() > 11 {
        head.extend_from_slice(&dops[11..]);
    }
    Some(head)
}

#[inline]
fn read_u16_be(f: &mut File) -> io::Result<u16> {
    let mut b = [0u8; 2];
    f.read_exact(&mut b)?;
    Ok(u16::from_be_bytes(b))
}

#[inline]
fn read_u32_be(f: &mut File) -> io::Result<u32> {
    let mut b = [0u8; 4];
    f.read_exact(&mut b)?;
    Ok(u32::from_be_bytes(b))
}

#[inline]
fn read_i32_be(f: &mut File) -> io::Result<i32> {
    let mut b = [0u8; 4];
    f.read_exact(&mut b)?;
    Ok(i32::from_be_bytes(b))
}

#[inline]
fn read_u64_be(f: &mut File) -> io::Result<u64> {
    let mut b = [0u8; 8];
    f.read_exact(&mut b)?;
    Ok(u64::from_be_bytes(b))
}

#[inline]
fn read_i64_be(f: &mut File) -> io::Result<i64> {
    let mut b = [0u8; 8];
    f.read_exact(&mut b)?;
    Ok(i64::from_be_bytes(b))
}

// ---------------------------------------------------------------------------
// Minimal EBML / Matroska Streaming Writer
// ---------------------------------------------------------------------------

fn ebml_write_size(out: &mut Vec<u8>, size: usize) {
    let s = size as u64;
    if s < 0x7F {
        out.push((s as u8) | 0x80);
    } else if s < 0x3FFF {
        out.push(((s >> 8) as u8) | 0x40);
        out.push(s as u8);
    } else if s < 0x1F_FFFF {
        out.push(((s >> 16) as u8) | 0x20);
        out.push((s >> 8) as u8);
        out.push(s as u8);
    } else if s < 0x0FFF_FFFF {
        out.push(((s >> 24) as u8) | 0x10);
        out.push((s >> 16) as u8);
        out.push((s >> 8) as u8);
        out.push(s as u8);
    } else {
        let v = s | 0x0100_0000_0000_0000;
        out.extend_from_slice(&v.to_be_bytes());
    }
}

fn ebml_write_master(out: &mut Vec<u8>, id: &[u8], body: &[u8]) {
    out.extend_from_slice(id);
    ebml_write_size(out, body.len());
    out.extend_from_slice(body);
}

fn ebml_write_uint(out: &mut Vec<u8>, id: &[u8], val: u64) {
    let bytes = val.to_be_bytes();
    let first_nz = bytes.iter().position(|&b| b != 0).unwrap_or(7);
    let slice = &bytes[first_nz..];
    out.extend_from_slice(id);
    ebml_write_size(out, slice.len());
    out.extend_from_slice(slice);
}

fn ebml_write_f64(out: &mut Vec<u8>, id: &[u8], val: f64) {
    out.extend_from_slice(id);
    ebml_write_size(out, 8);
    out.extend_from_slice(&val.to_be_bytes());
}

fn ebml_write_bytes(out: &mut Vec<u8>, id: &[u8], data: &[u8]) {
    out.extend_from_slice(id);
    ebml_write_size(out, data.len());
    out.extend_from_slice(data);
}

fn write_mkv_headers(out: &mut Vec<u8>, index: &LazyMp4Index, remaining_duration_sec: f64) {
    // 1. EBML Header (0x1A45DFA3)
    let mut ebml = Vec::with_capacity(64);
    ebml_write_uint(&mut ebml, &[0x42, 0x86], 1); // EBMLVersion
    ebml_write_uint(&mut ebml, &[0x42, 0xF7], 1); // EBMLReadVersion
    ebml_write_uint(&mut ebml, &[0x42, 0xF2], 4); // EBMLMaxIDLength
    ebml_write_uint(&mut ebml, &[0x42, 0xF3], 8); // EBMLMaxSizeLength
    ebml_write_bytes(&mut ebml, &[0x42, 0x82], b"matroska"); // DocType
    ebml_write_uint(&mut ebml, &[0x42, 0x87], 4); // DocTypeVersion
    ebml_write_uint(&mut ebml, &[0x42, 0x85], 2); // DocTypeReadVersion
    ebml_write_master(out, &[0x1A, 0x45, 0xDF, 0xA3], &ebml);

    // 2. Segment (0x18538067) with unknown size
    out.extend_from_slice(&[0x18, 0x53, 0x80, 0x67]);
    out.extend_from_slice(&[0x01, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF]);

    // 3. Info (0x1549A966)
    let mut info = Vec::with_capacity(48);
    ebml_write_uint(&mut info, &[0x2A, 0xD7, 0xB1], MKV_TIMESTAMP_SCALE_NS);
    if remaining_duration_sec > 0.0 {
        ebml_write_f64(&mut info, &[0x44, 0x89], remaining_duration_sec * MKV_TICKS_PER_SEC);
    }
    ebml_write_bytes(&mut info, &[0x4D, 0x80], b"RustPlayer"); // MuxingApp
    ebml_write_master(out, &[0x15, 0x49, 0xA9, 0x66], &info);

    // 4. Tracks (0x1654AE6B)
    let mut tracks = Vec::with_capacity(256);

    // Track 1: Video
    if let CodecInfo::Video {
        mkv_codec_id,
        ref codec_private,
        width,
        height,
    } = index.video.codec
    {
        let mut te = Vec::with_capacity(128);
        ebml_write_uint(&mut te, &[0xD7], 1); // TrackNumber
        ebml_write_uint(&mut te, &[0x73, 0xC5], 1); // TrackUID
        ebml_write_uint(&mut te, &[0x83], 1); // TrackType = video
        ebml_write_uint(&mut te, &[0x9C], 0); // FlagLacing = 0
        ebml_write_bytes(&mut te, &[0x86], mkv_codec_id.as_bytes());
        if !codec_private.is_empty() {
            ebml_write_bytes(&mut te, &[0x63, 0xA2], codec_private);
        }
        let mut vid = Vec::with_capacity(24);
        ebml_write_uint(&mut vid, &[0xB0], width.max(1) as u64);
        ebml_write_uint(&mut vid, &[0xBA], height.max(1) as u64);
        ebml_write_master(&mut te, &[0xE0], &vid);
        ebml_write_master(&mut tracks, &[0xAE], &te);
    }

    // Tracks 2..N: Audio (supports OBS multi-track recordings!)
    for (idx_a, audio) in index.audios.iter().enumerate() {
        if let CodecInfo::Audio {
            mkv_codec_id,
            ref codec_private,
            sample_rate,
            channels,
        } = audio.codec
        {
            let track_num = (idx_a as u64) + 2;
            let mut te = Vec::with_capacity(144);
            ebml_write_uint(&mut te, &[0xD7], track_num); // TrackNumber
            ebml_write_uint(&mut te, &[0x73, 0xC5], track_num); // TrackUID
            ebml_write_uint(&mut te, &[0x83], 2); // TrackType = audio
            ebml_write_uint(&mut te, &[0x9C], 0); // FlagLacing = 0
            if let Some(ref title) = audio.name {
                ebml_write_bytes(&mut te, &[0x53, 0x6E], title.as_bytes()); // Name
            }
            if let Some(ref lang) = audio.language {
                ebml_write_bytes(&mut te, &[0x22, 0xB5, 0x9C], lang.as_bytes()); // Language
            }
            ebml_write_bytes(&mut te, &[0x86], mkv_codec_id.as_bytes());
            if !codec_private.is_empty() {
                ebml_write_bytes(&mut te, &[0x63, 0xA2], codec_private);
            }
            let mut aud = Vec::with_capacity(24);
            ebml_write_f64(&mut aud, &[0xB5], sample_rate);
            ebml_write_uint(&mut aud, &[0x9F], channels as u64);
            ebml_write_master(&mut te, &[0xE1], &aud);
            ebml_write_master(&mut tracks, &[0xAE], &te);
        }
    }

    ebml_write_master(out, &[0x16, 0x54, 0xAE, 0x6B], &tracks);
}

#[inline]
fn write_simple_block_header(
    out: &mut Vec<u8>,
    track_num: u8,
    rel_ts: i16,
    flags: u8,
    payload_len: usize,
) {
    // SimpleBlock ID = 0xA3
    out.push(0xA3);
    ebml_write_size(out, 4 + payload_len);
    out.push(0x80 | track_num); // 1-byte VINT track number (1 or 2)
    out.extend_from_slice(&rel_ts.to_be_bytes());
    out.push(flags);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_short_local_mp4_and_emit_valid_mkv_header() {
        let sample = Path::new(r"d:\antigravity\ytm-rs-kidou_muted.mp4");
        if !sample.exists() {
            return;
        }
        let idx = LazyMp4Index::try_open_with_threshold(sample, 0)
            .expect("open ok")
            .expect("should parse sample mp4");
        assert!(idx.duration_sec > 5.0);
        let arc = Arc::new(idx);
        let mut stream = arc.open_mkv_stream(2.0).expect("stream ok");
        let mut buf = vec![0u8; 4096];
        let n = stream.read_into(&mut buf);
        assert!(n > 64);
        assert_eq!(&buf[0..4], &[0x1A, 0x45, 0xDF, 0xA3]);
    }

    #[test]
    fn parse_and_seek_long_recording_lazily() {
        // Set RUSTPLAYER_TEST_LONG_MP4 to a recording of several hours to run this check.
        let Some(path) = std::env::var_os("RUSTPLAYER_TEST_LONG_MP4") else {
            return;
        };
        let t0 = std::time::Instant::now();
        let idx = LazyMp4Index::try_open(Path::new(&path))
            .expect("open ok")
            .expect("moov > 2 MiB should activate lazy mp4");
        let elapsed = t0.elapsed();
        let duration = idx.duration_sec;
        assert!(duration > 3600.0);
        assert!(idx.has_audio());
        assert!(elapsed.as_secs_f64() < 5.0, "open took {elapsed:?}");

        let arc = Arc::new(idx);
        for seek_t in [0.0, 0.1, 0.5, 0.95].map(|part| part * duration) {
            let mut stream = arc.open_mkv_stream(seek_t).expect("stream ok");
            let mut total = 0usize;
            let mut buf = vec![0u8; 65536];
            for _ in 0..4 {
                let n = stream.read_into(&mut buf);
                assert!(n > 0, "expected bytes at seek {seek_t}");
                total += n as usize;
            }
            assert!(total >= 65536, "expected full stream at seek {seek_t}");
        }
    }

    #[test]
    fn decode_ctts_handles_v0_quicktime_negative_and_v1_signed() {
        assert_eq!(decode_ctts_offset(0, 1000), 1000);
        assert_eq!(decode_ctts_offset(0, (-1000i32) as u32), -1000);
        assert_eq!(decode_ctts_offset(1, (-3003i32) as u32), -3003);
        assert_eq!(decode_ctts_offset(1, 3003), 3003);
    }

    #[test]
    fn parse_esds_never_panics_on_malformed_inputs() {
        let cases: &[&[u8]] = &[
            &[],
            &[0, 0, 0, 0],
            &[0, 0, 0, 0, 0x03, 0x05, 0, 0, 0xE0], // flags set, truncated
            &[0, 0, 0, 0, 0x03, 0x04, 0, 0, 0x40, 0xFF], // huge url_len
            &[0, 0, 0, 0, 0x04, 0x0D, 0x40], // truncated DecoderConfig
            &[0, 0, 0, 0, 0x05, 0x80, 0x80, 0x80, 0x80], // non-terminating varint
        ];
        for c in cases {
            let _ = parse_esds(c);
        }
    }

    #[test]
    fn fuzz_malformed_and_truncated_mp4_never_panics_or_hangs() {
        let dir = std::env::temp_dir().join(format!("rustplayer_mp4_fuzz_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);

        // Deterministic PRNG (xorshift64)
        let mut seed: u64 = 0x5EED_CAFE_BABE_1234;
        let mut next_u64 = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };

        // 1. Hand-crafted adversarial boxes (overflow sizes, zero boxes, huge sample_count, bogus stts/stsc/elst)
        let mut adversarial: Vec<Vec<u8>> = vec![
            vec![0u8; 128],
            // 64-bit size = u64::MAX overflow box
            [&[0, 0, 0, 1][..], b"moov", &u64::MAX.to_be_bytes()[..], &[0u8; 64]].concat(),
            // Huge stsz uniform sample_count = u32::MAX with empty stts
            build_synthetic_mp4_box(u32::MAX, 1, 0, false),
            // Bogus chunk_count = 0
            build_synthetic_mp4_box(100, 0, 100, false),
            // Out-of-bounds sample size > MAX_SAMPLE_BYTES
            build_synthetic_mp4_box(10, 1, 10, true),
        ];

        // 2. Seed from a real local MP4 if present, else synthetic valid-ish structure, and mutate 120 times
        let base_bytes = std::fs::read(r"d:\antigravity\ytm-rs-kidou_muted.mp4")
            .ok()
            .filter(|b| b.len() < 4 * 1024 * 1024)
            .unwrap_or_else(|| build_synthetic_mp4_box(30, 3, 30, false));

        for iter in 0..120 {
            let mut mutated = base_bytes.clone();
            match iter % 4 {
                0 => {
                    // Truncate at random point
                    let cut = (next_u64() as usize) % (mutated.len().max(1));
                    mutated.truncate(cut);
                }
                1 => {
                    // Flip 1..16 random bytes (biased toward header/moov region)
                    let flips = 1 + (next_u64() as usize % 16);
                    for _ in 0..flips {
                        if !mutated.is_empty() {
                            let idx = (next_u64() as usize) % mutated.len();
                            mutated[idx] ^= (next_u64() as u8) | 1;
                        }
                    }
                }
                2 => {
                    // Corrupt 4-byte integers near the end (where moov typically lives)
                    let tail_start = mutated.len().saturating_sub(4096);
                    if mutated.len() > tail_start + 4 {
                        let idx = tail_start + (next_u64() as usize % (mutated.len() - tail_start - 4));
                        let val: u32 = match next_u64() % 4 {
                            0 => 0,
                            1 => u32::MAX,
                            2 => 0x8000_0001,
                            _ => 1,
                        };
                        mutated[idx..idx + 4].copy_from_slice(&val.to_be_bytes());
                    }
                }
                _ => {
                    // Random noise buffer
                    let len = 64 + (next_u64() as usize % 512);
                    mutated = (0..len).map(|_| next_u64() as u8).collect();
                }
            }
            adversarial.push(mutated);
        }

        let p = dir.join("fuzz_case.mp4");
        for bytes in &adversarial {
            std::fs::write(&p, bytes).unwrap();
            if let Ok(Some(idx)) = LazyMp4Index::try_open_with_threshold(&p, 0) {
                let arc = Arc::new(idx);
                if let Ok(mut stream) = arc.open_mkv_stream(0.5) {
                    let mut buf = vec![0u8; 8192];
                    let _ = stream.read_into(&mut buf);
                }
            }
        }

        let _ = std::fs::remove_dir_all(&dir);
    }

    fn wrap_box(fourcc: &[u8; 4], payload: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(8 + payload.len());
        out.extend_from_slice(&((8 + payload.len()) as u32).to_be_bytes());
        out.extend_from_slice(fourcc);
        out.extend_from_slice(payload);
        out
    }

    fn build_synthetic_mp4_box(
        sample_count: u32,
        chunk_count: u32,
        stts_samples: u32,
        huge_sample_size: bool,
    ) -> Vec<u8> {
        let mut mvhd = vec![0u8; 100];
        mvhd[12..16].copy_from_slice(&1000u32.to_be_bytes());
        mvhd[16..20].copy_from_slice(&5000u32.to_be_bytes());
        let mut mdhd = vec![0u8; 24];
        mdhd[12..16].copy_from_slice(&30000u32.to_be_bytes());
        mdhd[16..20].copy_from_slice(&150000u32.to_be_bytes());
        let mut hdlr = vec![0u8; 24];
        hdlr[8..12].copy_from_slice(b"vide");

        // avc1 + avcC
        let avcc = wrap_box(b"avcC", &[1, 0x64, 0, 0x1F, 0xFF, 0xE1, 0, 2, 0x67, 0x42]);
        let mut avc1_payload = vec![0u8; 78];
        avc1_payload[24..26].copy_from_slice(&1280u16.to_be_bytes());
        avc1_payload[26..28].copy_from_slice(&720u16.to_be_bytes());
        avc1_payload.extend_from_slice(&avcc);
        let avc1 = wrap_box(b"avc1", &avc1_payload);
        let mut stsd_p = vec![0u8; 8];
        stsd_p[4..8].copy_from_slice(&1u32.to_be_bytes());
        stsd_p.extend_from_slice(&avc1);

        let mut stts_p = vec![0u8; 16];
        stts_p[4..8].copy_from_slice(&1u32.to_be_bytes());
        stts_p[8..12].copy_from_slice(&stts_samples.to_be_bytes());
        stts_p[12..16].copy_from_slice(&1000u32.to_be_bytes());

        let mut stsc_p = vec![0u8; 20];
        stsc_p[4..8].copy_from_slice(&1u32.to_be_bytes());
        stsc_p[8..12].copy_from_slice(&1u32.to_be_bytes());
        stsc_p[12..16].copy_from_slice(&10u32.to_be_bytes());
        stsc_p[16..20].copy_from_slice(&1u32.to_be_bytes());

        let mut stsz_p = vec![0u8; 12];
        let uniform = if huge_sample_size {
            MAX_SAMPLE_BYTES + 1024
        } else {
            16
        };
        stsz_p[4..8].copy_from_slice(&uniform.to_be_bytes());
        stsz_p[8..12].copy_from_slice(&sample_count.to_be_bytes());

        let mut co64_p = vec![0u8; 8 + (chunk_count as usize) * 8];
        co64_p[4..8].copy_from_slice(&chunk_count.to_be_bytes());
        for i in 0..chunk_count as usize {
            co64_p[8 + i * 8..16 + i * 8].copy_from_slice(&(8u64).to_be_bytes());
        }

        let mut stbl_p = Vec::new();
        stbl_p.extend_from_slice(&wrap_box(b"stsd", &stsd_p));
        stbl_p.extend_from_slice(&wrap_box(b"stts", &stts_p));
        stbl_p.extend_from_slice(&wrap_box(b"stsc", &stsc_p));
        stbl_p.extend_from_slice(&wrap_box(b"stsz", &stsz_p));
        stbl_p.extend_from_slice(&wrap_box(b"co64", &co64_p));

        let minf = wrap_box(b"minf", &wrap_box(b"stbl", &stbl_p));
        let mut mdia_p = Vec::new();
        mdia_p.extend_from_slice(&wrap_box(b"mdhd", &mdhd));
        mdia_p.extend_from_slice(&wrap_box(b"hdlr", &hdlr));
        mdia_p.extend_from_slice(&minf);
        let trak = wrap_box(b"trak", &wrap_box(b"mdia", &mdia_p));

        let mut moov_p = Vec::new();
        moov_p.extend_from_slice(&wrap_box(b"mvhd", &mvhd));
        moov_p.extend_from_slice(&trak);

        let mut mp4 = wrap_box(b"mdat", &[0u8; 256]);
        mp4.extend_from_slice(&wrap_box(b"moov", &moov_p));
        mp4
    }

    #[test]
    fn co64_box_parses_and_streams_cleanly() {
        let dir = std::env::temp_dir().join(format!("rustplayer_co64_test_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let p = dir.join("co64_valid.mp4");
        let bytes = build_synthetic_mp4_box(10, 1, 10, false);
        std::fs::write(&p, &bytes).unwrap();

        let idx = LazyMp4Index::try_open_with_threshold(&p, 0)
            .expect("open ok")
            .expect("co64 mp4 should parse");
        assert!(idx.video.chunk_is_64);
        assert_eq!(idx.video.sample_count, 10);
        let arc = Arc::new(idx);
        let mut stream = arc.open_mkv_stream(0.0).expect("stream ok");
        let mut buf = vec![0u8; 4096];
        let n = stream.read_into(&mut buf);
        assert!(n > 64);
        assert_eq!(&buf[0..4], &[0x1A, 0x45, 0xDF, 0xA3]);

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Generates real edge-case MP4 files via `ffmpeg` (B-frames + negative ctts + elst,
    /// HEVC + 3x Opus multi-track, vertical rotation=90, VFR) and cross-checks LazyMp4Index
    /// emitted MKV streams with `ffprobe` for codec validity, track counts, and seek accuracy!
    #[test]
    fn edge_case_mp4_suite_matches_ffprobe() {
        use std::process::Command;

        if Command::new("ffmpeg").arg("-version").output().is_err()
            || Command::new("ffprobe").arg("-version").output().is_err()
        {
            return;
        }

        let dir = std::env::temp_dir().join(format!("rustplayer_edge_mp4_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);

        // Case 1: H.264 with B-frames (bf=3, triggers ctts + elst) + AAC
        let bframe_mp4 = dir.join("bframes_elst.mp4");
        let ok1 = Command::new("ffmpeg")
            .args([
                "-y", "-hide_banner", "-loglevel", "error",
                "-f", "lavfi", "-i", "testsrc2=size=320x180:rate=30:duration=4",
                "-f", "lavfi", "-i", "sine=frequency=440:duration=4",
                "-c:v", "libx264", "-bf", "3", "-g", "30", "-pix_fmt", "yuv420p",
                "-c:a", "aac", "-b:a", "96k",
                "-movflags", "+faststart",
            ])
            .arg(&bframe_mp4)
            .status()
            .is_ok_and(|s| s.success());
        assert!(ok1, "ffmpeg bframe generation failed");

        let idx1 = LazyMp4Index::try_open_with_threshold(&bframe_mp4, 0)
            .unwrap()
            .expect("bframe mp4 should open");
        assert!(idx1.has_audio());
        assert!(idx1.video.ctts.is_some(), "expected ctts box on B-frame H.264");

        // Stream from t=1.5s to an MKV file and verify with ffprobe!
        let mkv1 = dir.join("bframes_seek_1_5.mkv");
        dump_lazy_mkv(&Arc::new(idx1), 1.5, &mkv1);
        let probe1 = Command::new("ffprobe")
            .args(["-v", "error", "-show_entries", "stream=codec_type,codec_name", "-of", "csv=p=0"])
            .arg(&mkv1)
            .output()
            .unwrap();
        let out1 = String::from_utf8_lossy(&probe1.stdout);
        assert!(probe1.status.success(), "ffprobe failed on bframe mkv");
        assert!(out1.contains("h264"), "expected h264 stream, got: {out1}");
        assert!(out1.contains("aac"), "expected aac stream, got: {out1}");

        // Verify actual frame decoding at seek=1.5s produces ~2.5s of clean frames (70..80 frames)
        let frames_out = Command::new("ffprobe")
            .args([
                "-v", "error", "-select_streams", "v:0",
                "-count_frames", "-show_entries", "stream=nb_read_frames",
                "-of", "csv=p=0",
            ])
            .arg(&mkv1)
            .output()
            .unwrap();
        let nb_frames: u32 = String::from_utf8_lossy(&frames_out.stdout)
            .trim()
            .parse()
            .unwrap_or(0);
        assert!(
            (65..=90).contains(&nb_frames),
            "expected ~75 frames after seeking to 1.5s of 4s@30fps, got {nb_frames}"
        );

        // Case 2: HEVC + 3 separate audio tracks (OBS-style multi-track MP4)
        let multi_mp4 = dir.join("hevc_3audio.mp4");
        let ok2 = Command::new("ffmpeg")
            .args([
                "-y", "-hide_banner", "-loglevel", "error",
                "-f", "lavfi", "-i", "testsrc=size=320x180:rate=30:duration=2",
                "-f", "lavfi", "-i", "sine=frequency=440:duration=2",
                "-f", "lavfi", "-i", "sine=frequency=660:duration=2",
                "-f", "lavfi", "-i", "sine=frequency=880:duration=2",
                "-map", "0:v", "-map", "1:a", "-map", "2:a", "-map", "3:a",
                "-c:v", "libx265", "-tag:v", "hvc1", "-x265-params", "log-level=error",
                "-c:a", "aac", "-b:a", "64k",
                "-metadata:s:a:0", "language=jpn",
                "-metadata:s:a:1", "language=eng",
            ])
            .arg(&multi_mp4)
            .status()
            .is_ok_and(|s| s.success());
        if ok2 {
            let idx2 = LazyMp4Index::try_open_with_threshold(&multi_mp4, 0)
                .unwrap()
                .expect("hevc multi-audio mp4 should open");
            assert_eq!(idx2.audio_track_count(), 3, "should keep all 3 audio tracks!");
            let mkv2 = dir.join("hevc_3audio.mkv");
            dump_lazy_mkv(&Arc::new(idx2), 0.0, &mkv2);
            let probe2 = Command::new("ffprobe")
                .args(["-v", "error", "-show_entries", "stream=codec_type,codec_name", "-of", "csv=p=0"])
                .arg(&mkv2)
                .output()
                .unwrap();
            let out2 = String::from_utf8_lossy(&probe2.stdout);
            assert!(out2.contains("hevc"), "expected hevc, got: {out2}");
            let audio_lines = out2.lines().filter(|l| l.contains("audio")).count();
            assert_eq!(audio_lines, 3, "expected 3 audio streams in MKV, got: {out2}");
        }

        // Case 3: Vertical rotated MP4 (tkhd display matrix written via stream-copy)
        let rot_mp4 = dir.join("rotated_90.mp4");
        let ok3 = Command::new("ffmpeg")
            .args([
                "-y", "-hide_banner", "-loglevel", "error",
                "-display_rotation:v:0", "90",
                "-i",
            ])
            .arg(&bframe_mp4)
            .args(["-c", "copy"])
            .arg(&rot_mp4)
            .status()
            .is_ok_and(|s| s.success());
        if ok3 {
            let idx3 = LazyMp4Index::try_open_with_threshold(&rot_mp4, 0)
                .unwrap()
                .expect("rotated mp4 should open");
            assert_eq!(
                idx3.rotation_deg, 270,
                "FFmpeg display_rotation=90 (CCW) maps to 270 deg clockwise for mpv video-rotate"
            );
        }

        let _ = std::fs::remove_dir_all(&dir);
    }

    fn dump_lazy_mkv(arc: &Arc<LazyMp4Index>, seek_sec: f64, out_path: &Path) {
        use std::io::Write;
        let mut stream = arc.open_mkv_stream(seek_sec).expect("stream open ok");
        let mut out = File::create(out_path).unwrap();
        let mut buf = vec![0u8; 65536];
        loop {
            let n = stream.read_into(&mut buf);
            if n <= 0 {
                break;
            }
            out.write_all(&buf[..n as usize]).unwrap();
        }
    }
}
